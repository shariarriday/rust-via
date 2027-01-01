import { BackupError, isRecord } from '$lib/backup/backup';
import { actsIn } from '$lib/macros/routine';
import { ACTIONS, MACRO_ACTIONS, splitTurn, takesValue, WHENS } from './actions';
import { actsOf } from './doings';
import {
  appId,
  wordsId,
  type Binding,
  type Macro,
  type Profile,
  type Scene,
  type Setting,
} from './model';
import { emptyMacrosDoNothing } from './older';

/*
 * One profile in a file, to pass on, with the macros and scenes its hotkeys use.
 *
 * Whoever opens such a file may not know who made it. So it is read field by field, and
 * only what is read here gets in: nothing can hide in a field that is not shown.
 */

export interface SharedProfile {
  readonly profile: Profile;
  readonly macros: readonly Macro[];
  readonly scenes: readonly Scene[];
}

const KIND = 'rust-via-profile';
const VERSION = 1;

/** Leaves out the macros and scenes that no hotkey of the profile uses. */
export function withWhatItUses({ profile, macros, scenes }: SharedProfile): SharedProfile {
  const { bindings } = profile;
  const names = scenes.map(({ name }) => name);
  const shown = bindings
    .flatMap((binding) => actsOf(binding, macros))
    .filter(({ action }) => action === 'scene')
    .map(({ value }) => splitTurn(value.trim(), names)[0]);
  const isPlayed = ({ name }: Macro) =>
    bindings.some(({ action, value }) => action === 'play' && value === name);
  return {
    profile,
    macros: macros.filter(isPlayed),
    scenes: scenes.filter(({ name }) => shown.includes(name)),
  };
}

/** What goes into the file. Hotkeys that are only begun have no keys yet. */
export function shareProfile({ profile, macros, scenes }: SharedProfile): object {
  const name = profile.name.trim() || 'Unnamed';
  const bindings = profile.bindings.filter(({ trigger }) => trigger.trim());
  const shared = withWhatItUses({ profile: { ...profile, name, bindings }, macros, scenes });
  return { kind: KIND, version: VERSION, ...shared };
}

const damaged = (what: string) =>
  new BackupError(`the profile is damaged, ${what} cannot be read.`);

function read<T>(value: unknown, isRight: (value: unknown) => value is T, what: string): T {
  if (!isRight(value)) throw damaged(what);
  return value;
}

const isText = (value: unknown): value is string => typeof value === 'string';
const isName = (value: unknown): value is string => isText(value) && value.trim() !== '';
const isFlag = (value: unknown): value is boolean => typeof value === 'boolean';
const isColour = (value: unknown): value is string =>
  isText(value) && /^#[0-9a-f]{6}$/i.test(value);
const isBytes = (value: unknown): value is number[] =>
  Array.isArray(value) &&
  value.every((byte) => Number.isInteger(byte) && (byte as number) >= 0 && (byte as number) < 256);
const isOneOf =
  <T extends string>(known: readonly { readonly value: T }[]) =>
  (value: unknown): value is T =>
    known.some((one) => one.value === value);

function readList<T>(
  value: unknown,
  what: string,
  readItem: (item: Record<string, unknown>) => T,
): T[] {
  if (!Array.isArray(value)) throw damaged(what);
  return value.map((item) => readItem(read(item, isRecord, what)));
}

/** A list of names, each once however it is written. */
function readNames(value: unknown, what: string, id: (name: string) => string): string[] {
  if (!Array.isArray(value)) throw damaged(what);
  const names = value.map((name) => read(name, isName, what).trim());
  return names.filter((name, at) => names.findIndex((other) => id(other) === id(name)) === at);
}

/** Characters in a macro. Nobody would look through more. */
const LONGEST = 20_000;

/** Macro text that does only what this version can tell about. */
function readMacroText(value: unknown, what: string): string {
  const text = read(value, isText, what);
  if (text.length > LONGEST) throw new BackupError(`${what} is too long to look through.`);
  const isKnown = isOneOf(MACRO_ACTIONS);
  const unknown = actsIn(text).find(({ action }) => !isKnown(action));
  if (unknown) throw new BackupError(`${what} cannot do “${unknown.action}” in this version.`);
  return text;
}

function readBinding(item: Record<string, unknown>): Binding {
  const trigger = read(item.trigger, isName, 'a hotkey');
  const what = `the hotkey “${trigger}”`;
  const action = read(item.action, isOneOf(ACTIONS), what);
  const value =
    action === 'macro' ? readMacroText(item.value, what) : read(item.value, isText, what);
  return {
    trigger,
    action,
    // What the review does not show must not get in.
    value: !takesValue(action) ? '' : action === 'play' ? value.trim() : value,
    when: read(item.when, isOneOf(WHENS), what),
    enabled: read(item.enabled, isFlag, what),
  };
}

const readLighting = (value: unknown, what: string): Setting[] =>
  readList(value, what, ({ command, value }) => ({
    command: read(command, isBytes, what),
    value: read(value, isBytes, what),
  }));

function readProfile(value: unknown): Profile {
  const item = read(value, isRecord, 'it');
  const light = item.hotkeyLight === null ? null : read(item.hotkeyLight, isRecord, 'its lighting');
  return {
    name: read(item.name, isName, 'its name').trim(),
    apps: readNames(item.apps, 'the list of its apps', appId),
    // A file from before there were any is for every window of its apps.
    titleWords: readNames(item.titleWords ?? [], 'the words for the title', wordsId),
    onlyOwnHotkeys: read(item.onlyOwnHotkeys ?? false, isFlag, 'which hotkeys work there'),
    bindings: readList(item.bindings, 'a hotkey', readBinding),
    lighting: readLighting(item.lighting, 'its lighting'),
    matchScreen: read(item.matchScreen, isFlag, 'its lighting'),
    hotkeyLight: light && {
      color: read(light.color, isColour, 'its lighting'),
      only: read(light.only, isFlag, 'its lighting'),
    },
  };
}

function refuseTwins(all: readonly { readonly name: string }[], what: string): void {
  const twin = all.find(({ name }, at) => all.findIndex((other) => other.name === name) !== at);
  if (twin) throw new BackupError(`the profile is damaged, two ${what} are called “${twin.name}”.`);
}

/**
 * Reads a profile file. The core checks the hotkeys themselves when they are added.
 * @throws {BackupError} when it is something else, damaged, or from a newer version.
 */
export function readShared(json: unknown): SharedProfile {
  if (!isRecord(json) || json.kind !== KIND) {
    const isBackup = isRecord(json) && (json.layers !== undefined || json.desktop !== undefined);
    throw new BackupError(
      isBackup
        ? 'this is a backup of a whole setup. Restore it in Settings.'
        : 'this is not a profile.',
    );
  }
  const version = read(json.version, Number.isInteger as (value: unknown) => value is number, 'it');
  if (version > VERSION) {
    throw new BackupError('it was made with a newer version of rust-via. Update the app first.');
  }
  if (version < VERSION) throw damaged('its version');
  const macros = readList(json.macros, 'a macro', ({ name, text }) => {
    const known = read(name, isName, 'a macro').trim();
    return { name: known, text: readMacroText(text, `the macro “${known}”`) };
  });
  const scenes = readList(json.scenes, 'a lighting scene', ({ name, lighting }) => ({
    name: read(name, isName, 'a lighting scene').trim(),
    lighting: readLighting(lighting, 'a lighting scene'),
  }));
  refuseTwins(macros, 'macros');
  refuseTwins(scenes, 'lighting scenes');
  const profile = readProfile(json.profile);
  // Only an older version writes such hotkeys: unfinished ones are left out of a file.
  const bindings = emptyMacrosDoNothing(profile.bindings, macros);
  return withWhatItUses({ profile: { ...profile, bindings }, macros, scenes });
}
