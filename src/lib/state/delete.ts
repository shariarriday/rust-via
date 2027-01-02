import { tick } from 'svelte';
import type { ToastStore } from './toasts.svelte';

/** What something is deleted from: the profiles, or the keyboard's macros. */
interface Store {
  /** Makes a change that is a step of its own. */
  step(change: () => void): void;
  undo(): unknown;
  onNextStep(passed: () => void): void;
}

/** What is deleted. */
interface Deletion {
  /** Tells that it is done. */
  readonly said: string;
  readonly change: () => void;
  /** Gives the focus to what came back. */
  readonly show: () => unknown;
}

/**
 * Deletes something without asking first, and offers to have it back. That is
 * for as long as it was the last thing done, as the offer undoes that.
 */
export function deleteAndOffer(
  store: Store,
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
