import { vendorProductId } from '$lib/definition/types';
import type { Native } from '$lib/native';
import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
import { BackupError, type LayoutBackupFile } from './backup';
import {
  automationsIn,
  collectDesktop,
  programsIn,
  readDesktop,
  restoreDesktop,
  type DesktopBackup,
} from './desktop';

/** Where a setup lives: on the keyboard, and in the desktop app. */
export interface SetupPlaces {
  readonly controller: KeyboardController;
  /** Null in a plain browser. */
  readonly native: Native | null;
}

/** What a backup file holds: the keyboard's part, this computer's, or both. */
export interface Setup extends Partial<Omit<LayoutBackupFile, 'app'>> {
  app?: Partial<LayoutBackupFile['app']>;
  desktop?: DesktopBackup;
}

/** What restoring a backup would do, for the user to agree to. */
export interface RestorePlan {
  /** Whether the connected keyboard takes its part. */
  readonly keyboard: boolean;
  readonly desktop: DesktopBackup | null;
  /** Why the keyboard's part of the backup is left out, if it is. */
  readonly leftOut: string | null;
  readonly message: string;
}

/**
 * Whether the keyboard shows the lighting saved on it. While every light is off, or a
 * profile, a scene or a plugin shows, what it tells is not the user's own choice.
 */
export async function showsOwnLighting({ controller, native }: SetupPlaces): Promise<boolean> {
  return !native || controller.isDemo || (await native.lightsStatus()).own;
}

/** The connected keyboard's part. Its lighting is left out while it shows something else. */
export async function collectKeyboard(places: SetupPlaces): Promise<LayoutBackupFile> {
  const { controller } = places;
  let own = await showsOwnLighting(places);
  if (own) {
    // It may have been changed with the keyboard's own keys.
    await controller.flushPendingWrites();
    await controller.followMenuValues();
    // Something else may have started to show while reading.
    own = await showsOwnLighting(places);
  }
  const backup = controller.exportBackup(await controller.readKeys());
  if (!own) delete backup.customValues;
  return backup;
}

/** Everything there is to back up now. */
export async function collectSetup(places: SetupPlaces): Promise<Setup> {
  const { controller, native } = places;
  return {
    ...(controller.ready && (await collectKeyboard(places))),
    ...(native && { desktop: await collectDesktop(native) }),
  };
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

/** Why the connected keyboard cannot take the keyboard's part of a backup; null when it can. */
function misfit(json: Record<string, unknown>, { definition, ready }: KeyboardController) {
  const name = typeof json.name === 'string' ? json.name : 'another keyboard';
  if (!ready || !definition) {
    return `The keymap, keyboard macros and lighting are left out, because no keyboard is connected: they are for ${name}.`;
  }
  if (json.vendorProductId === vendorProductId(definition.vendorId, definition.productId)) {
    return null;
  }
  return `The keymap, keyboard macros and lighting are left out: they are for ${name}, not for the connected keyboard.`;
}

/**
 * Checks a backup, and says what restoring it replaces. `source` names it in a sentence.
 * @throws {BackupError} when nothing in it can be restored here.
 */
export function planRestore(json: unknown, source: string, places: SetupPlaces): RestorePlan {
  const { controller, native } = places;
  const desktop = native && readDesktop(json);
  const hasKeyboard = isObject(json) && json.layers !== undefined;
  if (!desktop && !controller.ready) {
    throw new BackupError(
      hasKeyboard
        ? 'This backup holds only a keyboard. Connect the keyboard first.'
        : 'This is not a backup file.',
    );
  }
  const leftOut = desktop && hasKeyboard ? misfit(json, controller) : null;
  const keyboard = !desktop || (hasKeyboard && !leftOut);
  // Says what is wrong before anything is asked or replaced.
  if (keyboard) controller.readBackup(json);

  const has = (part: string) => isObject(json) && json[part] !== undefined;
  const onKeyboard = [
    'keymap',
    ...(has('macros') ? ['macros'] : []),
    ...(has('customValues') ? ['lighting'] : []),
  ];
  const parts = [
    keyboard && `${new Intl.ListFormat('en-GB').format(onKeyboard)} on the keyboard`,
    desktop && 'profiles, hotkeys and live lights on this computer',
  ].filter(Boolean);
  const what = parts.length > 1 ? `The ${parts.join(', and the ')},` : `The ${parts[0]}`;
  const programs = desktop ? programsIn(desktop) : [];
  const automations = desktop ? automationsIn(desktop) : 0;
  const message = [
    `${what} will be replaced with ${source}.`,
    leftOut,
    programs.length && `It can start these programs: ${programs.join(', ')}.`,
    // What they type can start more than the programs that can be found.
    automations === 1 && 'It has 1 automation, which acts by itself.',
    automations > 1 && `It has ${automations} automations, which act by themselves.`,
  ];
  return { keyboard, desktop, leftOut, message: message.filter(Boolean).join(' ') };
}

/** Puts back what was planned. Returns what the user should know about it. */
export async function restoreSetup(
  json: unknown,
  { keyboard, desktop, leftOut }: RestorePlan,
  { controller, native }: SetupPlaces,
): Promise<string[]> {
  const notes = leftOut ? [leftOut] : [];
  // First what may still be refused, so the keyboard is not changed for nothing.
  if (native && desktop) notes.push(...(await restoreDesktop(native, desktop)));
  if (keyboard) notes.push(...(await controller.importBackup(json)));
  return notes;
}
