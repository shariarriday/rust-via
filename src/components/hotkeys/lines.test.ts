import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import type { Binding } from '$lib/profiles/model';
import { FakeNative, newProfile } from '../../test/fake-native';
import { leave } from '../../test/leave';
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
  const onprofile = vi.fn();
  render(HotkeysTab, { props: { store, plugins, toasts, onprofile } });
  return { native, store, toasts, onprofile };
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
    await setup(some, (native) => {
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
    const { native, toasts } = await setup(empty);
    expect(screen.queryByRole('navigation', { name: 'On this tab' })).not.toBeInTheDocument();
    const add = (name: RegExp) => screen.getByRole('button', { name });
    expect(add(/Caps Lock/)).toHaveAccessibleDescription(/Esc when you tap it/);
    await fireEvent.click(add(/Caps Lock/));
    // Nothing is missing, so there is no form to fill in.
    await waitFor(() => expect(lines()[0]).toHaveFocus());
    expect(lines().map(text)).toEqual(['CAPS tapped Act as Escape', 'CAPS held Act as Left Ctrl']);
    expect(forms()).toEqual([]);
    // It works already, so there is something to try.
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('CAPS works now.'));
    toasts.items.at(-1)!.action!.run();
    expect(screen.getByLabelText('Box to try hotkeys in')).toHaveFocus();
    await waitFor(() => expect(native.trying).toBe('Default'));

    await fireEvent.click(add(/address in a few letters/));
    const shortcuts = region('Text shortcuts');
    const address = await waitFor(() => shortcuts.getByLabelText('What takes its place'));
    await waitFor(() => expect(address).toHaveFocus());
    await fireEvent.click(add(/key for the microphone/));
    await waitFor(() => expect(forms()[0]).toHaveFocus());
    expect(screen.queryByRole('button', { name: /key for the microphone/ })).toBeNull();
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings).toHaveLength(3));
    // Whoever wants one may want more, until the tab is opened again.
    expect(screen.getByText('Most people want some of these')).toBeInTheDocument();
  });

  it('is offered to be tried once it works, and every other one once', async () => {
    const { native, toasts } = await setup(empty);
    await fireEvent.click(screen.getByRole('button', { name: /key for an app/ }));
    await screen.findByText('Not active: 1 hotkey.');
    expect(screen.getByText('Saved.')).toBeVisible();
    expect(toasts.items).toEqual([]);

    await fireEvent.input(forms()[0]!, { target: { value: 'F9' } });
    await fireEvent.input(region('Hotkeys').getByLabelText('Action value'), {
      target: { value: 'Wo' },
    });
    expect(await screen.findByText('Saves when you leave this entry.')).toBeVisible();
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(toasts.items).toEqual([]);
    expect(native.profiles.profiles[0]?.bindings[0]).toMatchObject({ trigger: '', value: '' });
    await leave();
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('F9 works now.'));
    expect(native.profiles.profiles[0]?.bindings[0]).toMatchObject({ trigger: 'F9', value: 'Wo' });
    expect(screen.getByText('Saved.')).toBeVisible();

    const use = screen.getByLabelText('Use hotkey F9');
    await fireEvent.click(use);
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings[0]?.enabled).toBe(false));
    await fireEvent.click(use);
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(toasts.items).toHaveLength(1);
  });
});

describe('the line below', () => {
  const undo = () => screen.getByRole('button', { name: 'Undo' });
  const ctrl = (key: string, on: Element = document.body) =>
    fireEvent.keyDown(on, { key, ctrlKey: true });

  it('undoes and redoes, also with the keys, but not in a text', async () => {
    const { native, store } = await setup();
    const states = () => native.profiles.profiles[0]!.bindings.map(({ enabled }) => enabled);
    expect(undo()).toBeDisabled();
    await fireEvent.click(screen.getByLabelText('Use hotkey F2'));
    await waitFor(() => expect(states()).toEqual([true, false, true, true]));
    await fireEvent.click(screen.getByLabelText('Use hotkey F3'));
    await waitFor(() => expect(states()).toEqual([true, false, false, true]));
    await fireEvent.click(undo());
    await waitFor(() => expect(states()).toEqual([true, false, true, true]));

    await fireEvent.click(line(/^F1/));
    await ctrl('z', forms()[0]);
    expect(store.canUndo).toBe(true);
    await ctrl('z', region('Hotkeys').getByLabelText('Action'));
    await waitFor(() => expect(states()).toEqual([true, true, true, true]));
    // What was unfolded stays so.
    expect(forms()).toHaveLength(1);
    await ctrl('y');
    await ctrl('y');
    await waitFor(() => expect(states()).toEqual([true, false, false, true]));
    expect(screen.getByRole('button', { name: 'Redo' })).toBeDisabled();
  });

  it('has a deleted hotkey back, and does not offer to try what is not new', async () => {
    const { native, toasts } = await setup();
    await fireEvent.click(line(/^F2/));
    await fireEvent.click(region('Hotkeys').getByRole('button', { name: 'Remove key F2' }));
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings).toHaveLength(3));
    expect(toasts.items.map(({ message }) => message)).toEqual(['Deleted the hotkey F2.']);
    await fireEvent.click(undo());
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings[1]?.trigger).toBe('F2'));
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(toasts.items).toEqual([]);
  });

  it('has the focus on what came back with the button of the message', async () => {
    const { native, toasts } = await setup(some, (native) => {
      native.profiles.rules = [
        { trigger: { on: 'locked' }, action: 'volume', value: 'mute on', enabled: true },
      ];
    });
    const bring = () => toasts.items.at(-1)!.action!.run();
    // Also when it is not among those that were found.
    await fireEvent.click(line(/^F2/));
    await fireEvent.click(region('Hotkeys').getByRole('button', { name: 'Remove key F2' }));
    const find = screen.getByLabelText('Find a hotkey');
    await fireEvent.input(find, { target: { value: 'zoom' } });
    bring();
    await waitFor(() => expect(line(/^F2/)).toHaveFocus());

    const rule = () => region('Automations').getByRole('button', { expanded: false });
    await fireEvent.click(rule());
    await fireEvent.click(screen.getByRole('button', { name: 'Remove automation 1' }));
    await waitFor(() => expect(native.profiles.rules).toEqual([]));
    bring();
    await waitFor(() => expect(rule()).toHaveFocus());
  });

  it('reads out what is not active, and not each time that something is saved', async () => {
    await setup();
    const status = screen.getAllByRole('status').at(-1)!;
    expect(status.textContent).toBe('');
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    await waitFor(() => expect(status).toHaveTextContent('Not active: 1 hotkey.'));
    expect(screen.getByText('Saved.').closest('[role="status"], [aria-live]')).toBeNull();
  });

  it('says what is undone where nobody sees it, and leads to a profile', async () => {
    const { store, toasts, onprofile } = await setup();
    store.addProfile();
    const show = () => screen.getByRole('button', { name: 'Show what is not active' });
    expect(await screen.findByText(/^Not active: 1 profile in the Profiles tab\./)).toBeVisible();
    await fireEvent.click(show());
    expect(onprofile).toHaveBeenCalledWith(store.profiles[2]);
    await fireEvent.click(undo());
    expect(toasts.items.at(-1)?.message).toBe('Undone in the Profiles tab.');
  });

  it('says that nothing could be saved, until that works again', async () => {
    const { native } = await setup();
    native.rejectSave = 'the disk is full';
    await fireEvent.click(screen.getByLabelText('Use hotkey F2'));
    expect(await screen.findByText('Could not save: the disk is full')).toBeVisible();
    await fireEvent.click(screen.getByLabelText('Use hotkey F3'));
    expect(await screen.findByText('Saved.')).toBeVisible();
    expect(native.profiles.profiles[0]?.bindings.map(({ enabled }) => enabled)).toEqual([
      true,
      false,
      false,
      true,
    ]);
  });
});

describe('hotkeys that are not active', () => {
  it('are kept with the reason beside them, while the rest is saved', async () => {
    const { native } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    await fireEvent.click(line(/^F1/));
    await fireEvent.input(forms()[0]!, { target: { value: 'F9' } });
    expect(await screen.findByText('Not active: 1 hotkey.')).toBeVisible();
    expect(line(/^No keys yet/)).toHaveAccessibleDescription('Not finished: it has no keys yet.');
    await leave();
    const saved = () => native.profiles.profiles[0]!.bindings.map(({ trigger }) => trigger);
    await waitFor(() => expect(saved()).toEqual(['F9', 'F2', 'F3', 'F4', '']));
    // It says so for as long as it is there.
    expect(screen.getByText('Not active: 1 hotkey.')).toBeVisible();
  });

  it('say at once and steadily that their keys are taken', async () => {
    const { native, store } = await setup();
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
    expect(store.amiss.hotkeys).toHaveLength(1);

    await fireEvent.input(region('Hotkeys').getByLabelText('Action value'), {
      target: { value: 'Calc' },
    });
    await waitFor(() =>
      expect(line(/Calc$/)).toHaveAccessibleDescription(
        'Not active: F2 is already used: Open Excel.',
      ),
    );
    // The one that was there first goes on working.
    expect(line(/Excel$/)).not.toHaveAccessibleDescription();
    await leave();
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings).toHaveLength(5));
    expect(native.profiles.profiles[0]?.bindings[4]).toMatchObject({ trigger: 'F2' });
    expect(screen.getByText('Not active: 1 hotkey.')).toBeVisible();
  });

  it('say what is the matter where the focus goes, which is at what is gone', async () => {
    await setup([newProfile('Default', { bindings: [hotkey('F1', 'Greet', { action: 'play' })] })]);
    const why = 'Not finished: there is no macro called "Greet".';
    await fireEvent.click(screen.getByRole('button', { name: 'Show what is not active' }));
    const choice = await waitFor(() => region('Hotkeys').getByLabelText('Action value'));
    await waitFor(() => expect(choice).toHaveFocus());
    expect(choice).toBeInvalid();
    expect(region('Hotkeys').getByRole('group', { name: 'Hotkey F1' })).toHaveAccessibleDescription(
      why,
    );
  });

  it('tell what is wrong from what is missing, and each can be shown', async () => {
    const { native } = await setup([
      newProfile('Default', {
        bindings: [hotkey('F1', ''), hotkey('Ctrl+nope', 'Word'), hotkey('F3', 'Zoom')],
      }),
    ]);
    expect(line(/nope/)).toHaveAccessibleDescription(
      'Not active: unknown key "nope" in "Ctrl+nope".',
    );
    expect(screen.getByText('Not active: 2 hotkeys.')).toBeVisible();
    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'zoom' } });
    const show = screen.getByRole('button', { name: 'Show what is not active' });
    await fireEvent.click(show);
    await waitFor(() => expect(region('Hotkeys').getByLabelText('Action value')).toHaveFocus());
    expect(forms()[0]).toHaveValue('F1');
    await fireEvent.click(show);
    await waitFor(() => expect(forms()[1]).toHaveFocus());
    await fireEvent.click(line(/^F3/));
    await fireEvent.input(forms().at(-1)!, { target: { value: 'F4' } });
    await leave();
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings[2]?.trigger).toBe('F4'));
  });
});
