import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { AppList, InstalledApp } from '$lib/profiles/apps';
import { InstalledApps } from '$lib/state/apps.svelte';
import AppField from './AppField.svelte';

const NAMES = { Word: 'WINWORD.EXE', WordPad: 'wordpad.exe', Zoom: 'Zoom.exe' };
const apps: AppList = {
  all: Object.entries(NAMES).map(([name, program]) => ({ name, program, switches: true })),
  refresh: vi.fn(async () => {}),
};

/** A list that takes its time, and what makes it arrive. */
function late() {
  let arrive = () => {};
  const read = new Promise<InstalledApp[]>((done) => (arrive = () => done([...apps.all])));
  return { apps: new InstalledApps({ installedApps: () => read }), arrive };
}

function setup(change: { fills?: 'name' | 'program'; recent?: string[]; apps?: AppList } = {}) {
  const props = { value: '', fills: 'name' as const, apps, 'aria-label': 'App', ...change };
  render(AppField, { props });
  const field = screen.getByRole('combobox', { name: 'App' });
  const type = (value: string) => fireEvent.input(field, { target: { value } });
  /** Tells whether the field left the key to whatever is around it. */
  const press = (key: string) => fireEvent.keyDown(field, { key });
  const options = () => screen.queryAllByRole('option').map((one) => one.textContent.trim());
  const chosen = () => {
    const id = field.getAttribute('aria-activedescendant');
    return id && document.getElementById(id);
  };
  return { field, type, press, options, chosen };
}

describe('AppField', () => {
  it('suggests apps, chosen with the keyboard', async () => {
    const { field, type, press, options, chosen } = setup();
    expect(field).toHaveAttribute('aria-expanded', 'false');
    await fireEvent.focus(field);
    expect(apps.refresh).toHaveBeenCalled();
    expect(options()).toEqual([]);

    await type('wo');
    expect(field).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByRole('listbox', { name: 'Apps' }).id).toBe(
      field.getAttribute('aria-controls'),
    );
    expect(options()).toEqual(['Word WINWORD.EXE', 'WordPad wordpad.exe']);
    expect(screen.getByText('2 apps to choose from')).toBeInTheDocument();
    expect(chosen()).toBeNull();

    expect(await press('ArrowDown')).toBe(false);
    expect(chosen()).toHaveTextContent('Word WINWORD.EXE');
    expect(chosen()).toHaveAttribute('aria-selected', 'true');
    await press('ArrowDown');
    await press('ArrowDown');
    expect(chosen()).toHaveTextContent('Word WINWORD.EXE');
    await press('ArrowUp');
    // This Enter must not send the form, and the next one does.
    expect(await press('Enter')).toBe(false);
    expect(field).toHaveValue('WordPad');
    expect(options()).toEqual([]);
    expect(await press('Enter')).toBe(true);
  });

  it('is chosen with the mouse, and fills in the program', async () => {
    const { field, options } = setup({ fills: 'program', recent: ['zoom.exe', 'vim'] });
    await fireEvent.click(field);
    expect(options()[0]).toBe('Zoom zoom.exe');
    expect(options()).toHaveLength(4);
    // The field keeps the focus, or the list would be gone before the click.
    expect(await fireEvent.mouseDown(screen.getByRole('option', { name: /WordPad/ }))).toBe(false);
    expect(field).toHaveValue('wordpad.exe');
  });

  it('takes anything else that is typed, and leaves Esc and Enter alone then', async () => {
    const { field, type, press, options } = setup();
    await type('C:\\Games\\a.exe');
    expect(options()).toEqual([]);
    expect(await press('Escape')).toBe(true);
    expect(await press('Enter')).toBe(true);
    await type('w');
    expect(await press('Escape')).toBe(false);
    expect(options()).toEqual([]);
    expect(field).toHaveValue('w');
    await fireEvent.change(field);
    expect(field).toHaveValue('w');
    await type('w');
    await fireEvent.blur(field);
    expect(options()).toEqual([]);
  });

  it('knows the program of a name typed in full', async () => {
    const { field, type } = setup({ fills: 'program' });
    await type('word');
    await fireEvent.change(field);
    await waitFor(() => expect(field).toHaveValue('WINWORD.EXE'));
  });

  it('knows it, too, when the list only comes after that', async () => {
    const { apps, arrive } = late();
    const { field, type } = setup({ fills: 'program', apps });
    await fireEvent.focus(field);
    await type('word');
    await fireEvent.change(field);
    expect(field).toHaveValue('word');
    arrive();
    await waitFor(() => expect(field).toHaveValue('WINWORD.EXE'));
  });

  it('leaves what is typed meanwhile alone', async () => {
    const { apps, arrive } = late();
    const { field, type, options } = setup({ fills: 'program', apps });
    await type('zoom');
    await fireEvent.change(field);
    await type('word');
    arrive();
    await waitFor(() => expect(options()).toHaveLength(2));
    expect(field).toHaveValue('word');
  });

  it('marks nothing in a new list, where another app has the place', async () => {
    const { apps, arrive } = late();
    const { field, type, press, options, chosen } = setup({ apps, recent: ['wordy'] });
    await fireEvent.focus(field);
    await type('wo');
    await press('ArrowDown');
    expect(chosen()).toHaveTextContent('wordy');
    arrive();
    await waitFor(() => expect(options()).toHaveLength(3));
    expect(chosen()).toBeNull();
    expect(await press('Enter')).toBe(true);
    expect(field).toHaveValue('wo');
  });

  it('puts the list away for Tab, and keeps it while the mouse is on its scrollbar', async () => {
    const { field, type, press, options } = setup();
    await type('wo');
    expect(await fireEvent.mouseDown(screen.getByRole('listbox', { name: 'Apps' }))).toBe(false);
    expect(options()).toHaveLength(2);
    expect(await press('Tab')).toBe(true);
    expect(options()).toEqual([]);
    expect(field).toHaveValue('wo');
  });

  it('works without the list', async () => {
    const { field, type, press, options } = setup({ apps: { all: [], refresh: async () => {} } });
    await fireEvent.focus(field);
    await type('firefox');
    await press('ArrowDown');
    expect(options()).toEqual([]);
    expect(field).toHaveValue('firefox');
  });
});
