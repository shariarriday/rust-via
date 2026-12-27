import { UnsupportedCommandError } from '$lib/hid/errors';
import type { ToastStore } from '$lib/state/toasts.svelte';
import { errorMessage } from '$lib/utils/async';

/** What the settings are busy with, one thing at a time. */
export class Task {
  busy = $state(false);

  constructor(private readonly toasts: ToastStore) {}

  /** Does it, and says so when it fails. */
  async run(label: string, work: () => Promise<void>): Promise<void> {
    this.busy = true;
    try {
      await work();
    } catch (error) {
      const message =
        error instanceof UnsupportedCommandError
          ? 'the keyboard firmware does not support this.'
          : errorMessage(error);
      this.toasts.push('error', `${label} failed: ${message}`);
    } finally {
      this.busy = false;
    }
  }
}
