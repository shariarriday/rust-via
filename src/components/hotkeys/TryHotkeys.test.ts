import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { ConfirmStore } from '$lib/state/confirm.svelte';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import { FakeNative, newProfile } from '../../test/fake-native';
import { unfoldAll } from '../../test/unfold';
import HotkeysTab from './HotkeysTab.svelte';

async function setup(prepare: (native: FakeNative) => void = () => {}) {
  const native = new FakeNative();
  native.profiles.profiles = [
    newProfile('Default', {
      bindings: [{ trigger: 'F1', action: 'run', value: 'calc', when: 'press', enabled: true }],
    }),
    newProfile('Code', { apps: ['code'] }),
  ];
  prepare(native);
  const store = new ProfilesStore(native);
  await store.load();
  const plugins = new PluginsStore(native);
  const props = { store, plugins, toasts: new ToastStore(), confirm: new ConfirmStore() };
  const view = render(HotkeysTab, { props });
  await unfoldAll();
  const card = within(screen.getByRole('region', { name: 'Try them here' }));
  return { native, store, card, box: card.getByLabelText('Box to try hotkeys in'), ...view };
}

describe('trying hotkeys out', () => {
  it('has them work while the box has the focus', async () => {
    const { native, card, box } = await setup();
    expect(card.getByRole('status')).toHaveTextContent('Hotkeys rest.');
    expect(native.asked).toEqual([]);
    await fireEvent.focus(box);
    await waitFor(() => expect(card.getByRole('status')).toHaveTextContent('Hotkeys work now'));
    expect(native.trying).toBe('Default');
    await fireEvent.blur(box);
    expect(card.getByRole('status')).toHaveTextContent('Hotkeys rest.');
    await waitFor(() => expect(native.trying).toBeNull());

    await fireEvent.change(card.getByLabelText('With the hotkeys of'), {
      target: { value: 'Code' },
    });
    await fireEvent.focus(box);
    await waitFor(() => expect(native.trying).toBe('Code'));
  });

  it('says how to leave the box when Tab is a hotkey', async () => {
    const { box } = await setup();
    expect(box).toHaveAccessibleDescription(/Shift\+Tab/);
  });

  it('has them rest once keys are recorded, or the tab is closed', async () => {
    const { native, box, unmount } = await setup();
    box.focus();
    await waitFor(() => expect(native.trying).toBe('Default'));
    const record = screen.getByRole('button', { name: /^Record key/ });
    record.focus();
    await fireEvent.click(record);
    await waitFor(() => expect(native.trying).toBeNull());

    box.focus();
    await waitFor(() => expect(native.trying).toBe('Default'));
    unmount();
    await waitFor(() => expect(native.trying).toBeNull());
    expect(native.asked.at(-1)).toBeNull();
  });

  it('says which hotkeys are not saved yet', async () => {
    const { store, card } = await setup();
    expect(card.queryByText(/last saved/)).not.toBeInTheDocument();
    store.addBinding(store.profiles[0]);
    store.profiles[0]!.bindings[1]!.trigger = 'F7';
    expect(await card.findByText(/last saved/)).toHaveTextContent('Not saved yet: F7.');
    // A profile that is not saved has none to try.
    store.addProfile('gimp');
    const options = within(card.getByLabelText('With the hotkeys of')).getAllByRole('option');
    expect(options.map(({ textContent }) => textContent?.trim())).toEqual([
      'Default (every app)',
      'Code',
    ]);
  });

  it('says why they do nothing', async () => {
    const { native, card, box } = await setup();
    const problem = 'Hotkeys work with the VIA keyboard only, while it is on its cable.';
    native.rejectSave = problem;
    await fireEvent.focus(box);
    await waitFor(() => expect(card.getByRole('status')).toHaveTextContent(problem));
    // Once it is there they work.
    await waitFor(() => expect(card.getByRole('status')).toHaveTextContent('Hotkeys work now'));
    await fireEvent.blur(box);

    native.setStatus({ paused: true });
    await waitFor(() => expect(card.getByRole('status')).toHaveTextContent('are paused'));
    native.setStatus({ paused: false, pinned: true, profile: 'Code' });
    expect(await card.findByText(/You stay with Code/)).toBeInTheDocument();
    expect(card.queryByLabelText('With the hotkeys of')).not.toBeInTheDocument();
  });
});
