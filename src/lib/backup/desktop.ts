import type { QuietSettings } from '$lib/lighting/quiet';
import type { PluginBackend } from '$lib/plugins/model';
import type { ProfilesBackend } from '$lib/native';
import type { Binding, ProfilesConfig } from '$lib/profiles/model';
import { errorMessage } from '$lib/utils/async';
import { BackupError } from './backup';

/** What the desktop app keeps on this computer, inside a backup file. */
export interface DesktopBackup {
  readonly profiles: Omit<ProfilesConfig, 'paused'>;
  /** The most important first. */
  readonly plugins: readonly {
    readonly id: string;
    readonly enabled: boolean;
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
  const { profiles, macros, snippets, scenes, screen, tapTime } = config;
  return {
    profiles: { profiles, macros, snippets, scenes, screen, tapTime },
    plugins: plugins.map(({ id, enabled, settings }) => ({ id, enabled, settings })),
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
  if (!valid) throw new BackupError('The profiles and plugins in this backup are damaged.');
  return desktop as unknown as DesktopBackup;
}

/** What the hotkeys in a backup would start: worth a look when it is somebody else's. */
export function programsIn({ profiles }: DesktopBackup): string[] {
  const starts = ({ action }: Binding) => action === 'run' || action === 'open';
  const bindings = profiles.profiles.flatMap((profile) => profile.bindings ?? []);
  return [...new Set(bindings.filter(starts).map(({ value }) => value))];
}

/** Puts everything back. Returns what could not be. */
export async function restoreDesktop(desktop: Desktop, backup: DesktopBackup): Promise<string[]> {
  const { paused } = await desktop.getProfiles();
  await desktop.saveProfiles({ ...backup.profiles, paused });
  await desktop.configureQuietLights(backup.quiet);

  const problems: string[] = [];
  const installed = (await desktop.plugins()).map(({ id }) => id);
  const known = backup.plugins.filter(({ id }) => installed.includes(id));
  for (const { id, settings, enabled } of known) {
    try {
      await desktop.configurePlugin(id, settings);
      await desktop.enablePlugin(id, enabled);
    } catch (error) {
      problems.push(`Plugin "${id}": ${errorMessage(error)}`);
    }
  }
  await desktop.orderPlugins(known.map(({ id }) => id));
  const missing = backup.plugins.filter(({ id }) => !installed.includes(id)).map(({ id }) => id);
  if (missing.length) problems.push(`These plugins are not installed: ${missing.join(', ')}.`);
  return problems;
}
