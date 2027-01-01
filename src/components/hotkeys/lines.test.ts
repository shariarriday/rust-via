import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { ConfirmStore } from '$lib/state/confirm.svelte';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import type { Binding } from '$lib/profiles/model';
import { FakeNative, newProfile } from '../../test/fake-native';
import HotkeysTab from './HotkeysTab.svelte';

const hotkey = (trigger: string, value: string, change: Partial<Binding> = {}): Binding => ({
  trigger,
  action: 'open',
  value,
  when: 'press',
  enabled: true,
  ...change,
});

const some = [
  newProfile('Default', {
    bindings: ['Word', 'Excel', 'Paint', 'Zoom'].map((app, at) => hotkey(`F${at + 1}`, app)),
  }),
  newProfile('Code', {
    apps: ['code'],
    bindings: [hotkey('CAPS+T', 'Terminal', { when: 'hold', enabled: false })],
  }),
];

async function setup(profiles = some, prepare: (native: FakeNative) => void = () => {}) {
  const native = new FakeNative();
  native.profiles.profiles = structuredClone(profiles);
  prepare(native);
  const store = new ProfilesStore(native);
  const plugins = new PluginsStore(native);
  await Promise.all([store.load(), plugins.load()]);
  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  render(HotkeysTab, { props: { store, plugins, toasts, confirm } });
  const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));
  return { native, store, toasts, confirm, save };
}

const region = (name: string) => within(screen.getByRole('region', { name }));
const lines = () =>
  region('Hotkeys')
    .queryAllByRole('button')
    .filter((button) => button.hasAttribute('aria-expanded'));
const line = (name: RegExp) => lines().find((one) => name.test(text(one)!))!;
const forms = () => region('Hotkeys').queryAllByLabelText('Key or shortcut');
const text = (element: HTMLElement) => element.textContent?.replace(/\s+/g, ' ').trim();

describe('hotkeys as lines', () => {
  it('shows one line each under a heading for its profile, and unfolds the form', async () => {
    const warn = vi.spyOn(console, 'warn');
    await setup();
    expect(forms()).toEqual([]);
    const headings = region('Hotkeys').getAllByRole('heading', { level: 3 });
    expect(headings.map(text)).toEqual(['Default Every app', 'Code code']);
    const code = within(region('Hotkeys').getByRole('list', { name: 'Hotkeys of Code' }));
    expect(text(code.getByRole('button'))).toBe('CAPS+T held Open Terminal');
    // The switch needs no unfolding.
    expect(code.getByLabelText('Use hotkey CAPS+T')).not.toBeChecked();

    await fireEvent.click(line(/^F2/));
    expect(line(/^F2/)).toHaveAttribute('aria-expanded', 'true');
    expect(forms()).toHaveLength(1);
    expect(forms()[0]).toHaveValue('F2');
    await fireEvent.input(region('Hotkeys').getByLabelText('Action value'), {
      target: { value: 'Outlook' },
    });
    expect(text(line(/^F2/))).toBe('F2 Open Outlook');
    await fireEvent.click(line(/^F2/));
    expect(forms()).toEqual([]);
    expect(warn).not.toHaveBeenCalled();
  });

  it('needs no heading for a single profile', async () => {
    await setup([some[0]!]);
    expect(region('Hotkeys').queryAllByRole('heading', { level: 3 })).toEqual([]);
    expect(lines()).toHaveLength(4);
  });

  it('is one stop for Tab, and the arrow keys go through every profile', async () => {
    await setup();
    const stops = () => lines().filter((one) => one.tabIndex === 0);
    expect(stops()).toEqual([line(/^F1/)]);
    line(/^F1/).focus();
    await fireEvent.keyDown(line(/^F1/), { key: 'End' });
    expect(line(/^CAPS/)).toHaveFocus();
    await waitFor(() => expect(stops()).toEqual([line(/^CAPS/)]));
    await fireEvent.keyDown(line(/^CAPS/), { key: 'ArrowUp' });
    expect(line(/^F4/)).toHaveFocus();
  });

  it('opens a new one at its keys, and goes on to the next line when one is removed', async () => {
    await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    await waitFor(() => expect(forms()).toHaveLength(1));
    expect(forms()[0]).toHaveFocus();
    expect(line(/^No keys yet/)).toHaveAttribute('aria-expanded', 'true');
    await fireEvent.click(region('Hotkeys').getByRole('button', { name: /^Remove key/ }));
    await waitFor(() => expect(line(/^CAPS/)).toHaveFocus());
  });

  it('unfolds what a search leads to, once there are few', async () => {
    await setup();
    const find = screen.getByLabelText('Find a hotkey');
    await fireEvent.input(find, { target: { value: 'open' } });
    expect(lines()).toHaveLength(5);
    expect(forms()).toEqual([]);
    // Words that are only on the line count, too.
    await fireEvent.input(find, { target: { value: 'open exc' } });
    expect(forms()).toHaveLength(1);
    await fireEvent.keyDown(find, { key: 'Enter' });
    await waitFor(() => expect(forms()[0]).toHaveFocus());
    // What somebody is at work on stays, although it no longer matches.
    const value = region('Hotkeys').getByLabelText('Action value');
    await fireEvent.input(value, { target: { value: 'Calc' } });
    expect(text(line(/^F2/))).toBe('F2 Open Calc');
    await fireEvent.input(find, { target: { value: 'zoom' } });
    expect(lines().map(text)).toEqual(['F4 Open Zoom']);
  });

  it('folds automations, macros and text shortcuts as well', async () => {
    const { confirm } = await setup(some, (native) => {
      native.profiles.rules = [
        { trigger: { on: 'locked' }, action: 'volume', value: 'mute on', enabled: true },
      ];
      native.profiles.macros = [{ name: 'Greet', text: 'Hello' }];
      native.profiles.snippets = [{ typed: ';mail', text: 'me@example.com', enabled: true }];
    });
    const nav = within(screen.getByRole('navigation', { name: 'On this tab' }));
    expect(nav.getAllByRole('link').map(text)).toEqual([
      'Hotkeys 5',
      'Try them here',
      'Automations 1',
      'Computer macros 1',
      'Text shortcuts 1',
    ]);
    for (const link of nav.getAllByRole('link')) {
      const target = document.querySelector(link.getAttribute('href')!);
      expect(link).toHaveTextContent(target!.textContent!.trim());
    }
    const folded = (name: string) => region(name).getByRole('button', { expanded: false });
    expect(text(folded('Automations'))).toMatch(/^When the computer is locked: /);
    expect(text(folded('Computer macros'))).toBe('Greet Hello');
    expect(text(folded('Text shortcuts'))).toBe(';mail becomes me@example.com');

    await fireEvent.click(folded('Computer macros'));
    await fireEvent.click(region('Computer macros').getByRole('button', { name: 'Delete Greet' }));
    if (confirm.current) confirm.answer(true);
    await waitFor(() =>
      expect(region('Computer macros').getByRole('button', { name: 'New macro' })).toHaveFocus(),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'New text shortcut' }));
    await waitFor(() =>
      expect(region('Text shortcuts').getByLabelText('What you type')).toHaveFocus(),
    );
  });
});

describe('the first hotkey', () => {
  const empty = [newProfile('Default')];

  it('is ready-made, and what is left to fill in has the focus', async () => {
    const { native, save, toasts } = await setup(empty);
    expect(screen.queryByRole('navigation', { name: 'On this tab' })).not.toBeInTheDocument();
    const add = (name: RegExp) => screen.getByRole('button', { name });
    expect(add(/Caps Lock/)).toHaveAccessibleDescription(/Esc when you tap it/);
    await fireEvent.click(add(/Caps Lock/));
    // Nothing is missing, so there is no form to fill in.
    await waitFor(() => expect(lines()[0]).toHaveFocus());
    expect(lines().map(text)).toEqual(['CAPS tapped Act as Escape', 'CAPS held Act as Left Ctrl']);
    expect(forms()).toEqual([]);

    await fireEvent.click(add(/address in a few letters/));
    const shortcuts = region('Text shortcuts');
    const address = await waitFor(() => shortcuts.getByLabelText('What takes its place'));
    await waitFor(() => expect(address).toHaveFocus());
    await fireEvent.click(add(/key for the microphone/));
    await waitFor(() => expect(forms()[0]).toHaveFocus());
    expect(screen.queryByRole('button', { name: /key for the microphone/ })).toBeNull();

    await save();
    await waitFor(() => expect(toasts.items.at(-1)?.action?.label).toBe('Try it'));
    expect(native.profiles.profiles[0]?.bindings).toHaveLength(3);
    expect(screen.queryByText('Most people want some of these')).not.toBeInTheDocument();
    toasts.items.at(-1)!.action!.run();
    expect(screen.getByLabelText('Box to try hotkeys in')).toHaveFocus();
    await waitFor(() => expect(native.trying).toBe('Default'));
  });

  it('offers nothing to try while nothing works', async () => {
    const { save, toasts } = await setup(empty);
    await fireEvent.click(screen.getByRole('button', { name: /key for an app/ }));
    await screen.findByText(/^1 unfinished/);
    await save();
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('Changes saved.'));
    expect(toasts.items.at(-1)?.action).toBeUndefined();
  });
});

describe('unfinished hotkeys', () => {
  it('are kept with the reason beside them, while the rest is saved', async () => {
    const { native, save, toasts } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    await fireEvent.click(line(/^F1/));
    await fireEvent.input(forms()[0]!, { target: { value: 'F9' } });
    expect(await screen.findByText('1 unfinished: kept, but does nothing yet.')).toBeVisible();
    expect(line(/^No keys yet/)).toHaveAccessibleDescription('Not finished: it has no keys yet.');
    await save();
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('Changes saved.'));
    const saved = native.profiles.profiles[0]!.bindings.map(({ trigger }) => trigger);
    expect(saved).toEqual(['F9', 'F2', 'F3', 'F4', '']);
    // It says so for as long as it is there.
    expect(screen.getByText(/^1 unfinished/)).toBeVisible();
  });

  it('say at once and steadily that their keys are taken', async () => {
    const { native, store, save, toasts } = await setup();
    await fireEvent.change(screen.getByLabelText('Profile of the new hotkey'), {
      target: { value: '0' },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    const begun = () => line(/Open or focus app$/);
    await waitFor(() => expect(begun()).toHaveAccessibleDescription(/it has no keys yet/));
    await fireEvent.input(forms()[0]!, { target: { value: 'F2' } });
    expect(begun()).toHaveAccessibleDescription(/F2 is already used: Open Excel$/);
    // The core has answered by now.
    await waitFor(() => expect(begun()).toHaveAccessibleDescription(/say what it does/));
    expect(begun()).toHaveAccessibleDescription(
      'Not finished: say what it does. F2 is already used: Open Excel',
    );
    expect(line(/Excel$/)).not.toHaveAccessibleDescription();
    expect(store.amiss.wrong).toEqual([]);
    await save();
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('Changes saved.'));
    expect(native.profiles.profiles[0]?.bindings).toHaveLength(5);

    await fireEvent.input(region('Hotkeys').getByLabelText('Action value'), {
      target: { value: 'Calc' },
    });
    const twice = 'Used twice in this profile';
    await waitFor(() => expect(line(/Calc$/)).toHaveAccessibleDescription(twice));
    expect(line(/Excel$/)).toHaveAccessibleDescription(twice);
    expect(screen.getByText('2 entries are wrong. Put them right to save.')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Show what is wrong' })).toBeVisible();
  });

  it('say what is the matter where the focus goes, which is at what is gone', async () => {
    await setup([newProfile('Default', { bindings: [hotkey('F1', 'Greet', { action: 'play' })] })]);
    const why = 'Not finished: there is no macro called "Greet".';
    await fireEvent.click(screen.getByRole('button', { name: 'Show what is unfinished' }));
    const choice = await waitFor(() => region('Hotkeys').getByLabelText('Action value'));
    await waitFor(() => expect(choice).toHaveFocus());
    expect(choice).toBeInvalid();
    expect(region('Hotkeys').getByRole('group', { name: 'Hotkey F1' })).toHaveAccessibleDescription(
      why,
    );
  });

  it('are told apart from wrong ones, and each can be shown', async () => {
    const { save, toasts } = await setup([
      newProfile('Default', {
        bindings: [hotkey('F1', ''), hotkey('Ctrl+nope', 'Word'), hotkey('F3', 'Zoom')],
      }),
    ]);
    expect(line(/nope/)).toHaveAccessibleDescription(
      'Cannot be saved: unknown key "nope" in "Ctrl+nope".',
    );
    expect(screen.getByText('1 entry is wrong. Put it right to save.')).toBeVisible();
    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'zoom' } });
    const show = screen.getByRole('button', { name: 'Show what is wrong or unfinished' });
    await fireEvent.click(show);
    await waitFor(() => expect(region('Hotkeys').getByLabelText('Action value')).toHaveFocus());
    expect(forms()[0]).toHaveValue('F1');
    await fireEvent.click(show);
    await waitFor(() => expect(forms()[1]).toHaveFocus());
    await fireEvent.click(line(/^F3/));
    await fireEvent.input(forms().at(-1)!, { target: { value: 'F4' } });
    await save();
    await waitFor(() =>
      expect(toasts.items.at(-1)?.message).toBe(
        'Could not save: unknown key "nope" in "Ctrl+nope"',
      ),
    );
  });
});
