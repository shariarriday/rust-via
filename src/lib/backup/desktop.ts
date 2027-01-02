import type { QuietSettings } from '$lib/lighting/quiet';
import type { PluginBackend } from '$lib/plugins/model';
import { lightsKeys } from '$lib/plugins/visible';
import type { ProfilesBackend } from '$lib/native';
import { actsIn } from '$lib/macros/routine';
import type { ProfilesConfig } from '$lib/profiles/model';
import { emptyMacrosDoNothing } from '$lib/profiles/older';
import { errorMessage } from '$lib/utils/async';
import { BackupError } from './backup';

/** What the desktop app keeps on this computer, inside a backup file. */
export interface DesktopBackup {
  /** Since 2, a hotkey whose macro is empty is unfinished. Older backups have no version. */
  readonly version?: 2;
  readonly profiles: Omit<ProfilesConfig, 'paused'>;
  /** The most important first. */
  readonly plugins: readonly {
    readonly id: string;
    readonly enabled: boolean;
    /** Whether the user has had it on. Older backups do not say. */
    readonly begun?: boolean | null;
    readonly settings: object;
  }[];
  readonly quiet: QuietSettings;
}

type Desktop = ProfilesBackend & PluginBackend;

export async function collectDesktop(desktop: Desktop): Promise<DesktopBackup> {
  const [config, plugins, quiet] = await Promise.all([
    desktop.getProfiles(),
    desktop.plugins(),
    desktop.quietLights(),
  ]);
  const { profiles, macros, snippets, scenes, rules, screen, tapTime, inactive } = config;
  return {
    version: 2,
    profiles: {
      ...{ profiles, macros, snippets, scenes, rules, screen, tapTime },
      // So that of two that clash, the same one is active again.
      ...(inactive && { inactive }),
    },
    plugins: plugins.map(({ id, enabled, begun, settings }) => ({ id, enabled, begun, settings })),
    quiet,
  };
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

/**
 * The desktop part of a backup file, or null when it has none. The core checks
 * the settings themselves.
 * @throws {BackupError} when it cannot be one.
 */
export function readDesktop(json: unknown): DesktopBackup | null {
  const desktop = isObject(json) ? json.desktop : undefined;
  if (desktop === undefined) return null;
  const valid =
    isObject(desktop) &&
    isObject(desktop.profiles) &&
    Array.isArray(desktop.profiles.profiles) &&
    Array.isArray(desktop.plugins) &&
    desktop.plugins.every((plugin) => isObject(plugin) && isObject(plugin.settings)) &&
    isObject(desktop.quiet);
  if (!valid) throw new BackupError('The profiles and live lights in this backup are damaged.');
  const backup = desktop as unknown as DesktopBackup;
  return backup.version ? backup : fromOlder(backup);
}

/** Has keys that were switched off stay so. What an older backup lacks, the core fills in. */
function fromOlder(backup: DesktopBackup): DesktopBackup {
  const { macros = [] }: Partial<ProfilesConfig> = backup.profiles;
  const profiles = backup.profiles.profiles.map((profile) => ({
    ...profile,
    bindings: emptyMacrosDoNothing(profile.bindings ?? [], macros),
  }));
  return { ...backup, profiles: { ...backup.profiles, profiles } };
}

/**
 * Every program a backup could start: worth a look when it is somebody else's. Hotkeys and
 * automations start them, and so do macros, wherever they are written. Older backups lack
 * some of these.
 */
export function programsIn({ profiles }: DesktopBackup): string[] {
  const { macros = [], snippets = [], rules = [] }: Partial<ProfilesConfig> = profiles;
  const bindings = profiles.profiles.flatMap((profile) => profile.bindings ?? []);
  const texts = [...macros, ...snippets].map(({ text }) => text);
  const asked: { action: string; value: string }[] = [...bindings, ...rules];
  const acts = asked.flatMap((act) => (act.action === 'macro' ? actsIn(act.value) : [act]));
  acts.push(...texts.flatMap(actsIn));
  const starts = acts.filter(({ action }) => action === 'run' || action === 'open');
  // One that is unfinished names none yet.
  return [...new Set(starts.map(({ value }) => value.trim()))].filter(Boolean);
}

/** How many automations of a backup are on: they act without anybody asking. */
export function automationsIn({ profiles }: DesktopBackup): number {
  const { rules = [] }: Partial<ProfilesConfig> = profiles;
  // Files written by hand may leave it out.
  return rules.filter(({ enabled = true }: { enabled?: boolean }) => enabled).length;
}

/** Puts everything back. Returns what could not be. */
export async function restoreDesktop(desktop: Desktop, backup: DesktopBackup): Promise<string[]> {
  const { paused } = await desktop.getProfiles();
  // Backups from before there were automations have none.
  const { rules = [] }: Partial<ProfilesConfig> = backup.profiles;
  await desktop.saveProfiles({ ...backup.profiles, rules, paused });
  await desktop.configureQuietLights(backup.quiet);

  const problems: string[] = [];
  const installed = (await desktop.plugins()).map(({ id }) => id);
  const known = backup.plugins.filter(({ id }) => installed.includes(id));
  for (const { id, settings, enabled, begun } of known) {
    try {
      await desktop.configurePlugin(id, settings);
      // Where nobody knows, keys that are not lit may be the user's own choice.
      await desktop.enablePlugin(id, enabled, begun ?? lightsKeys(settings) === false);
    } catch (error) {
      problems.push(`Live light "${id}": ${errorMessage(error)}`);
    }
  }
  await desktop.orderPlugins(known.map(({ id }) => id));
  // Older backups have the screen's colour set up twice: for profiles and for the light bar.
  await desktop.shareScreenLight(false);
  const missing = backup.plugins.filter(({ id }) => !installed.includes(id)).map(({ id }) => id);
  if (missing.length) problems.push(`These plugins are not installed: ${missing.join(', ')}.`);
  return problems;
}
