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

/**
 * What a plugin that is on does now, and whether anything of it shows; null when that is not
 * known, or when nothing can show.
 */
export function doing(
  plugin: PluginStatus,
  all: readonly PluginStatus[],
  lights: LightsStatus,
  paused = false,
): { readonly text: string; readonly shows: boolean } | null {
  const { id, enabled, showing } = plugin;
  if (!enabled || lights.off || lights.strip === 'idle' || unseen(plugin, lights)) return null;
  if (paused) return { text: 'Paused', shows: false };
  // Nothing is drawn where there is no bar, whoever would have it.
  const barOwner = lights.strip === 'unsupported' ? null : lights.owner;
  const now = [
    barOwner === id && 'the light bar',
    lights.keysOwner === id && lights.keys && 'the keys',
    lights.marksOwner === id && lights.singleKeys && 'single keys',
  ].filter(Boolean);
  const later = lights.keysOwner === id && !lights.keys;
  if (now.length || later) {
    const places = now.length ? `On ${now.join(' and ')}` : 'On the keys';
    // While this window is in front, the keys show the user's own lighting.
    const wait = later ? `${now.length ? ', and on the keys' : ''} once you leave this window` : '';
    return { text: places + wait, shows: true };
  }
  if (!showing) return { text: 'Nothing to show now', shows: false };
  const first = all.find((other) => other.id === (barOwner ?? lights.keysOwner));
  return first ? { text: `Waits: ${first.name} goes first`, shows: false } : null;
}
