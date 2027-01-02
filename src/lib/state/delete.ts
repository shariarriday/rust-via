import { tick } from 'svelte';
import type { ProfilesStore } from './profiles.svelte';
import type { ToastStore } from './toasts.svelte';

/** What is deleted from the profiles. */
interface Deletion {
  /** Tells that it is done. */
  readonly said: string;
  readonly change: () => void;
  /** Gives the focus to what came back. */
  readonly show: () => unknown;
}

/**
 * Deletes something of the profiles without asking first, and offers to have it back. That is
 * for as long as it was the last thing done, as the offer undoes that.
 */
export function deleteAndOffer(
  store: ProfilesStore,
  toasts: ToastStore,
  { said, change, show }: Deletion,
): void {
  store.step(change);
  const run = async () => {
    store.undo();
    await tick();
    await show();
    // The message had the focus and is gone. What came back may be on another tab.
    if (document.activeElement === document.body)
      document.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
  };
  const id = toasts.offer('info', said, { label: 'Undo', run: () => void run() });
  store.onNextStep(() => toasts.dismiss(id));
}
