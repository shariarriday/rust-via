import { controlNumber } from '$lib/definition/menu-values';
import { keycodeNameForCode } from '$lib/keycodes/browser';
import type { LightingControls } from '$lib/lighting/preview';

/*
 * Per-app profiles, as the desktop app stores them (src-tauri/src/profiles.rs).
 * A profile without apps is the default: it applies everywhere, and the
 * profile of the app in front adds to it.
 */

export type Action = 'remap' | 'macro' | 'run';

export interface Binding {
  /** A key or shortcut, such as `Ctrl+Shift+F1` or `CAPS`. */
  trigger: string;
  action: Action;
  /** The key to act as, the macro text, or the command line. */
  value: string;
}

/** A VIA custom value: `command` is `[channel, id]`. */
export interface Setting {
  command: number[];
  value: number[];
}

export interface Profile {
  name: string;
  /** Program file names, such as `code.exe` or `firefox`. */
  apps: string[];
  bindings: Binding[];
  lighting: Setting[];
}

export interface ProfilesConfig {
  paused: boolean;
  profiles: Profile[];
}

export interface ProfilesStatus {
  paused: boolean;
  /** This window is in front, so profiles rest: keys and lighting are the keyboard's own. */
  resting: boolean;
  /** The last app in front other than this one. */
  app: string | null;
  profile: string | null;
  /** Apps seen in front lately, newest first. */
  recentApps: string[];
  /** What keeps profiles from working fully. */
  problems: string[];
}

export const ACTIONS: readonly { value: Action; label: string; placeholder: string }[] = [
  { value: 'remap', label: 'Act as key', placeholder: 'Key name, e.g. ESC' },
  { value: 'macro', label: 'Type macro', placeholder: 'Text and keys, e.g. Hi{KC_ENT}' },
  { value: 'run', label: 'Run command', placeholder: 'Command line, e.g. calc' },
];

/** Apps match by program name, ignoring case and `.exe`, as in the desktop app. */
export function appId(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/\.exe$/, '');
}

const MODIFIER_CODE = /^(Control|Shift|Alt|Meta|OS)(Left|Right)$/;

/** The trigger for a key press, such as `Ctrl+Shift+F1`; null for a lone modifier or an unknown key. */
export function triggerFromEvent(event: KeyboardEvent): string | null {
  if (MODIFIER_CODE.test(event.code)) return null;
  const name = keycodeNameForCode(event.code);
  if (!name) return null;
  const mods = [
    event.ctrlKey && 'Ctrl',
    event.shiftKey && 'Shift',
    event.altKey && 'Alt',
    event.metaKey && 'Win',
  ].filter(Boolean);
  return [...mods, name.replace(/^KC_/, '')].join('+');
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
