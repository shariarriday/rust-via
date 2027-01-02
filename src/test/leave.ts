import { fireEvent } from '@testing-library/svelte';

/** Goes on to something else, which is when what was typed counts. */
export async function leave(): Promise<void> {
  const field = document.activeElement;
  await fireEvent.click(document.querySelector('h2')!);
  if (field instanceof HTMLElement) field.blur();
}
