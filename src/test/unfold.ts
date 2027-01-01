import { fireEvent, screen } from '@testing-library/svelte';

/** Unfolds everything there is, as each entry of a list is one line at first. */
export async function unfoldAll(): Promise<void> {
  const lines = screen.queryAllByRole('button', { expanded: false });
  for (const line of lines) await fireEvent.click(line);
}
