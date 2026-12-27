import type { LightsStatus, PluginStatus } from './model';

/** A setting most plugins have: whether they light the keys. */
export const lightsKeys = (settings: object): boolean | undefined => {
  const { keys } = settings as { keys?: unknown };
  return typeof keys === 'boolean' ? keys : undefined;
};

/**
 * Why nothing a plugin shows can be seen on this keyboard, which has no light bar the app can
 * draw on: its `keys` are not lit, or it needs a `bar`. Null when something can be seen, or
 * when that is not known.
 */
export function unseen(plugin: PluginStatus, lights: LightsStatus): 'keys' | 'bar' | null {
  if (!plugin.enabled || lights.strip !== 'unsupported' || lights.singleKeys) return null;
  const keys = lightsKeys(plugin.settings);
  if (keys !== undefined) return keys ? null : 'keys';
  // The settings of built-in plugins tell all they can light. Others tell by what they show.
  return plugin.program === null || plugin.onlyOnStrip ? 'bar' : null;
}
