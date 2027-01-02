import { controlNumber } from '$lib/definition/menu-values';
import { keycodeNameForCode } from '$lib/keycodes/browser';
import type { LightingControls } from '$lib/lighting/preview';

/*
 * Per-app profiles, as the desktop app stores them (src-tauri/src/profiles.rs).
 * A profile without apps is the default: it applies everywhere, and the
 * profile of the app in front adds to it. One that names words for the title goes
 * before that of the whole app.
 */

export type Action =
  | 'remap'
  | 'macro'
  | 'play'
  | 'run'
  | 'open'
  | 'volume'
  | 'brightness'
  | 'output'
  | 'language'
  | 'window'
  | 'system'
  | 'text'
  | 'toggle'
  | 'profile'
  | 'scene'
  | 'overlay'
  | 'talk'
  | 'nothing';

/** How a hotkey is pressed. Only `press` acts at once. */
export type When = 'press' | 'tap' | 'hold' | 'double';

export interface Binding {
  /** A key or shortcut, such as `Ctrl+Shift+F1` or `CAPS`. */
  trigger: string;
  action: Action;
  /** What the action needs, such as a key, a command line or a name: see actions.ts. */
  value: string;
  when: When;
  /** Off keeps the hotkey without using it. */
  enabled: boolean;
}

/** A computer macro, which hotkeys play by its name. */
export interface Macro {
  name: string;
  text: string;
}

/** Text that expands while typing: `typed` becomes `text`, which is written like a macro. */
export interface Snippet {
  typed: string;
  text: string;
  enabled: boolean;
}

/** Lighting with a name, which hotkeys show. */
export interface Scene {
  name: string;
  lighting: Setting[];
}

export type Day = 'mon' | 'tue' | 'wed' | 'thu' | 'fri' | 'sat' | 'sun';

/** What sets an automation off. */
export type RuleTrigger =
  | { on: 'time'; /** Such as `09:00`. */ at: string; days: Day[] }
  | { on: 'appFront' | 'appLeft'; app: string }
  | { on: 'locked' | 'unlocked' | 'plugged' | 'unplugged' | 'callBegan' | 'callEnded' };

/** Something that happens by itself, without a key: see rules.ts. */
export interface Rule {
  trigger: RuleTrigger;
  action: Action;
  value: string;
  enabled: boolean;
}

/** A VIA custom value: `command` is `[channel, id]`. */
export interface Setting {
  command: number[];
  value: number[];
}

/** Lights the keys that have hotkeys. */
export interface HotkeyLight {
  color: string;
  /** Keeps the other keys dark. */
  only: boolean;
}

export interface Profile {
  name: string;
  /** Program file names, such as `code.exe` or `firefox`. */
  apps: string[];
  /** Only for windows of these apps that have one of these texts in their title. */
  titleWords: string[];
  /** The default profile's hotkeys and the text shortcuts rest while it is in use. */
  onlyOwnHotkeys: boolean;
  bindings: Binding[];
  lighting: Setting[];
  /** The keyboard's colour follows the screen while this profile is in use. */
  matchScreen: boolean;
  hotkeyLight: HotkeyLight | null;
}

/** How lights follow the screen (src-tauri/src/screen.rs). */
export interface Following {
  /** The display to follow, by its place in the display list: the primary one is 0. */
  display: number;
  /**
   * The colour of the keys. `vivid` lets the screen's colourful areas count most, `average`
   * treats all alike, and `edge` takes only the bottom, as the light bar does.
   */
  mode: 'average' | 'vivid' | 'edge';
  /** Updates per second, 1-30. */
  rate: number;
  /** How much of the previous colour each update keeps, 0-95 %: higher is calmer. */
  smoothing: number;
  /** The keyboard's saturation as a percentage of the screen's, 0-300. */
  saturation: number;
  followBrightness: boolean;
}

/** The keyboard's settings that show one colour. */
export interface ColourCommands {
  /** The keyboard's colour and brightness settings, `[channel, id]`. */
  color: number[];
  brightness: number[];
  /** The effect that shows one solid colour. */
  solid: Setting | null;
}

/**
 * How profiles show the screen's colour. They follow the screen as the screen light does, unless
 * they have a way of their own from before that was for both. Once it is `shared`, that is only
 * kept for an older version of the app.
 */
export type ScreenSettings = ColourCommands & Partial<Following> & { shared?: boolean };

/** Whether profiles have a way of their own to follow the screen. */
export const hasOwnWay = (screen: ScreenSettings): screen is ColourCommands & Following =>
  screen.rate !== undefined && !screen.shared;

/** The desktop app's defaults, which suit QMK's RGB matrix. */
export const DEFAULT_SCREEN: ScreenSettings = {
  color: [3, 4],
  brightness: [3, 1],
  solid: { command: [3, 2], value: [1] },
};

/** A device that plays sound. */
export interface SoundOutput {
  readonly name: string;
  /** The one in use. */
  readonly current: boolean;
}

/** A display the keyboard's colour can follow. */
export interface DisplayInfo {
  name: string;
  width: number;
  height: number;
  primary: boolean;
}

export interface ProfilesConfig {
  paused: boolean;
  profiles: Profile[];
  /** Macros that hotkeys of any profile can play. */
  macros: Macro[];
  /** Text shortcuts for every app. */
  snippets: Snippet[];
  scenes: Scene[];
  /** Automations. */
  rules: Rule[];
  screen: ScreenSettings;
  /** Milliseconds that tell a tap from a hold. */
  tapTime: number;
  /**
   * What was not active when they were like this. Whoever goes back to them passes it on, so
   * that of two that clash the same one works again. Left out when nobody knows.
   */
  inactive?: readonly Place[];
}

/** Where an entry is; `profile` is only for bindings. */
export interface Place {
  readonly list: 'profiles' | 'bindings' | 'macros' | 'snippets' | 'rules';
  readonly profile?: number;
  readonly at: number;
}

/** Why an entry is not at work (src-tauri/src/profiles/aside.rs). */
export interface Matter extends Place {
  /** It only lacks something. Otherwise it is wrong. Either way it is kept, and does nothing. */
  readonly unfinished: boolean;
  /** Such as `choose the program to open`. */
  readonly text: string;
}

export interface ProfilesStatus {
  paused: boolean;
  /** This window is in front, so profiles rest: keys and lighting are the keyboard's own. */
  resting: boolean;
  /** The last app in front other than this one. */
  app: string | null;
  profile: string | null;
  /** The user stays with this profile, whatever app is in front. */
  pinned: boolean;
  /** Only the hotkeys of that profile work, and no text shortcuts. */
  onlyOwnHotkeys: boolean;
  /** The lighting scene shown over the profile's lighting. */
  scene: string | null;
  /** The keyboard's colour is following the screen. */
  screen: boolean;
  /** Apps seen in front lately, newest first. */
  recentApps: string[];
  /** What happened to the profiles, until the user has read it. */
  notice: string | null;
  /** What keeps profiles from working fully. */
  problems: string[];
}

/** Apps match by program name, ignoring case and `.exe`, as in the desktop app. */
export function appId(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/\.exe$/, '');
}

/**
 * Words are found anywhere in a title, ignoring case and characters that nobody sees, as in
 * the desktop app (`fold` in src-tauri/src/titles.rs).
 */
export const wordsId = (words: string): string =>
  words
    .toLowerCase()
    .replace(/[\u0307\u00ad\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g, '')
    .replace(/\s+/g, ' ')
    .trim();

/** Whether two profiles for one app are for the same windows: with the same words, or all. */
export const sameWindows = (a: readonly string[], b: readonly string[]): boolean =>
  a.some((words) => b.some((other) => wordsId(other) === wordsId(words))) ||
  (!a.length && !b.length);

/** What a profile is for, such as `chrome.exe with “YouTube” in the title`. */
export function describeUse({ apps, titleWords }: Pick<Profile, 'apps' | 'titleWords'>): string {
  if (!apps.length) return 'Every app';
  const words = titleWords.map((text) => `“${text}”`).join(' or ');
  return apps.join(', ') + (words && ` with ${words} in the title`);
}

const MODIFIER_CODE = /^(Control|Shift|Alt|Meta|OS)(Left|Right)$/;

/** The name of a pressed key in a trigger, such as `F1`; null for a modifier or an unknown key. */
export function keyFromEvent(event: KeyboardEvent): string | null {
  if (MODIFIER_CODE.test(event.code)) return null;
  return keycodeNameForCode(event.code)?.replace(/^KC_/, '') ?? null;
}

/**
 * The trigger for a key press, such as `Ctrl+Shift+F1`, or `CAPS+T` while CAPS is `held`;
 * null for a lone modifier or an unknown key.
 */
export function triggerFromEvent(event: KeyboardEvent, held: string | null = null): string | null {
  const name = keyFromEvent(event);
  if (!name) return null;
  const mods = [
    event.ctrlKey && 'Ctrl',
    event.shiftKey && 'Shift',
    event.altKey && 'Alt',
    event.metaKey && 'Win',
    held,
  ].filter(Boolean);
  return [...mods, name].join('+');
}

/** The keyboard's lighting right now, as profile settings. */
export function currentLighting(
  controls: LightingControls,
  values: Readonly<Record<string, readonly number[]>>,
): Setting[] {
  return Object.values(controls).flatMap((control) => {
    const value = values[control.id];
    return value?.length ? [{ command: [...control.command], value: [...value] }] : [];
  });
}

/**
 * The settings that show one colour on this keyboard, from its definition's
 * lighting controls; null when it has no colour setting.
 */
export function screenCommands(controls: LightingControls): ColourCommands | null {
  const { color, brightness, effect } = controls;
  if (!color) return null;
  const solid = effect?.choices.find((choice) => /solid/i.test(choice.label));
  return {
    color: [...color.command],
    brightness: [...(brightness?.command ?? DEFAULT_SCREEN.brightness)],
    solid: effect && solid ? { command: [...effect.command], value: [solid.value] } : null,
  };
}

const MODES: Record<Following['mode'], string> = {
  vivid: 'vivid colours',
  average: 'the average colour',
  edge: 'the colour along the bottom',
};

/** How lights follow the screen, such as `display 1, vivid colours, 10 times a second, …`. */
export function describeFollowing(how: Following): string {
  const parts = [
    `display ${how.display + 1}`,
    MODES[how.mode],
    how.rate === 1 ? 'once a second' : `${how.rate} times a second`,
    `smoothing ${how.smoothing}%`,
    `saturation ${how.saturation}%`,
    how.followBrightness && 'as bright as the screen',
  ];
  return parts.filter(Boolean).join(', ');
}

/** How a display is named in a list, such as `Display 1: DP-1, 2560×1440 (primary)`. */
export function displayLabel(display: DisplayInfo, index: number): string {
  const primary = display.primary ? ' (primary)' : '';
  // Wayland does not tell until the user has chosen one.
  const size = display.width ? `, ${display.width}×${display.height}` : '';
  return `Display ${index + 1}: ${display.name}${size}${primary}`;
}

/** A short description of lighting settings, such as `Breathing · brightness 50%`. */
export function describeSettings(settings: readonly Setting[], controls: LightingControls): string {
  const same = (a: readonly number[], b: readonly number[]) => a.join() === b.join();
  const parts = settings.map((setting) => {
    const role = (Object.keys(controls) as (keyof LightingControls)[]).find((key) =>
      same(controls[key]!.command, setting.command),
    );
    const control = role && controls[role];
    if (!control) return `setting ${setting.command.join('/')}`;
    const number = controlNumber(control, setting.value);
    if (role === 'effect') {
      return control.choices.find((choice) => choice.value === number)?.label ?? `effect ${number}`;
    }
    if (role === 'color') return `hue ${number}`;
    return `${role} ${Math.round((number / (control.max || 255)) * 100)}%`;
  });
  return parts.join(' · ');
}
