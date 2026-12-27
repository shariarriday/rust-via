import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { ConfirmStore } from '$lib/state/confirm.svelte';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import { FakeNative } from '../../test/fake-native';
import HotkeysTab from './HotkeysTab.svelte';

async function setup() {
  const native = new FakeNative();
  native.profiles.profiles = [
    {
      name: 'Default',
      apps: [],
      bindings: [{ trigger: 'F1', action: 'run', value: 'calc', enabled: true }],
      lighting: [],
      matchScreen: false,
    },
    {
      name: 'Code',
      apps: ['code'],
      bindings: [{ trigger: 'F1', action: 'play', value: 'Greeting', enabled: true }],
      lighting: [],
      matchScreen: false,
    },
  ];
  native.profiles.macros = [{ name: 'Greeting', text: 'Hello' }];
  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  const store = new ProfilesStore(native);
  const plugins = new PluginsStore(native);
  await Promise.all([store.load(), plugins.load()]);
  render(HotkeysTab, { props: { store, plugins, toasts, confirm } });
  const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save hotkeys' }));
  return { native, toasts, confirm, save };
}

const hotkeys = () => within(screen.getByRole('region', { name: 'Hotkeys' }));
const macros = () => within(screen.getByRole('region', { name: 'Macro library' }));

describe('HotkeysTab', () => {
  it('lists the hotkeys of every profile and finds them', async () => {
    const warn = vi.spyOn(console, 'warn');
    await setup();
    expect(hotkeys().getAllByLabelText('Key or shortcut')).toHaveLength(2);
    expect(hotkeys().getByText('Replaces the one in Default')).toBeInTheDocument();
    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'calc' } });
    expect(hotkeys().getAllByLabelText('Key or shortcut')).toHaveLength(1);
    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'zzz' } });
    expect(hotkeys().getByText('Nothing matches.')).toBeInTheDocument();
    expect(warn).not.toHaveBeenCalled();
  });

  it('adds a hotkey that turns the lights off, and switches another one off', async () => {
    const warn = vi.spyOn(console, 'warn');
    const { native, save, toasts } = await setup();
    await fireEvent.click(hotkeys().getAllByRole('checkbox')[0]!);
    await fireEvent.change(screen.getByLabelText('Profile of the new hotkey'), {
      target: { value: '0' },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    const trigger = hotkeys().getAllByLabelText('Key or shortcut')[1]!;
    await fireEvent.click(screen.getByRole('button', { name: 'Record key without keys' }));
    await fireEvent.keyDown(trigger, { code: 'F12', key: 'F12', ctrlKey: true });
    expect(trigger).toHaveValue('Ctrl+F12');
    await fireEvent.change(hotkeys().getAllByLabelText('Action')[1]!, {
      target: { value: 'toggle' },
    });
    const value = hotkeys().getAllByLabelText('Action value')[1]!;
    expect(value).toHaveValue('rgb');
    expect(within(value).getByRole('option', { name: 'Music light' })).toBeInTheDocument();
    await save();
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('Hotkeys saved.'));
    expect(native.profiles.profiles[0]?.bindings).toEqual([
      { trigger: 'F1', action: 'run', value: 'calc', enabled: false },
      { trigger: 'Ctrl+F12', action: 'toggle', value: 'rgb', enabled: true },
    ]);
    expect(warn).not.toHaveBeenCalled();
  });

  it('records a macro and renames it everywhere', async () => {
    const { native, save } = await setup();
    await fireEvent.input(macros().getByLabelText('Macro name'), { target: { value: 'Hi' } });
    expect(hotkeys().getAllByLabelText('Action value')[1]).toHaveValue('Hi');
    await fireEvent.click(macros().getByRole('button', { name: 'Record Hi' }));
    const box = macros().getByLabelText('Recording Hi');
    await fireEvent.keyDown(box, { key: '!', code: 'Digit1', shiftKey: true });
    await fireEvent.keyDown(box, { key: 'Enter', code: 'Enter' });
    await fireEvent.keyDown(box, { key: 'Enter', code: 'Enter', repeat: true });
    await fireEvent.click(macros().getByRole('button', { name: 'Record Hi' }));
    expect(macros().getByLabelText('What Hi types')).toHaveValue('Hello!{KC_ENT}');
    await save();
    await waitFor(() =>
      expect(native.profiles.macros).toEqual([{ name: 'Hi', text: 'Hello!{KC_ENT}' }]),
    );
    expect(native.profiles.profiles[1]?.bindings[0]?.value).toBe('Hi');
  });

  it('asks before deleting a macro that hotkeys play', async () => {
    const { confirm } = await setup();
    await fireEvent.click(macros().getByRole('button', { name: 'New macro' }));
    await fireEvent.click(macros().getByRole('button', { name: 'Delete Macro 1' }));
    expect(confirm.current).toBeNull();
    await fireEvent.click(macros().getByRole('button', { name: 'Delete Greeting' }));
    expect(confirm.current?.message).toContain('Played by 1 hotkey.');
    confirm.answer(true);
    expect(await macros().findByText(/No macros yet/)).toBeInTheDocument();
    expect(hotkeys().getByText('Greeting (missing)')).toBeInTheDocument();
  });
});
