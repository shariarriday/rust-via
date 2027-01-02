import { planRestore, restoreSetup, type SetupPlaces } from '$lib/backup/setup';
import type { ConfirmStore } from '$lib/state/confirm.svelte';
import type { PluginsStore } from '$lib/state/plugins.svelte';
import type { ProfilesStore } from '$lib/state/profiles.svelte';
import type { RestorePointsStore } from '$lib/state/restore-points.svelte';
import type { ToastStore } from '$lib/state/toasts.svelte';

/** What restoring a backup touches. Only the desktop app has all of it. */
export interface RestoreContext extends SetupPlaces {
  readonly toasts: ToastStore;
  readonly confirm: ConfirmStore;
  readonly profiles: ProfilesStore | null;
  readonly plugins: PluginsStore | null;
  readonly restorePoints: RestorePointsStore | null;
}

/**
 * Restores a backup file or a restore point, once the user has seen what that does.
 * `source` names it in a sentence, and `point` is the id of a restore point.
 */
export async function askAndRestore(
  json: unknown,
  source: string,
  context: RestoreContext,
  point?: number,
): Promise<void> {
  const { toasts, confirm, profiles, plugins, restorePoints } = context;
  const plan = planRestore(json, source, context);
  const ok = await confirm.ask({
    title: 'Restore this backup?',
    message: plan.message,
    confirmLabel: 'Restore',
  });
  if (!ok) return;

  // So that the copy of how it was has the last edits, and none of them comes after the backup.
  await profiles?.done();
  const restore = async () => {
    // From the tray or with a hotkey, while the question was open.
    if (plan.keyboard && plugins?.lights.off) throw new Error('the lights were turned off.');
    try {
      const notes = await restoreSetup(json, plan, context);
      toasts.push('success', 'Backup restored.');
      for (const note of notes) toasts.push('info', note);
    } finally {
      // Also after a problem halfway. A keyboard's backup has nothing to do with profiles.
      if (plan.desktop) await Promise.all([profiles?.reload(), plugins?.refresh()]);
    }
  };
  await (restorePoints ? restorePoints.before('restore', restore, point) : restore());
}
