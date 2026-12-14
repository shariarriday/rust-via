import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import ProfilesTab from './ProfilesTab.svelte';
import { createDemoKeyboard } from '$lib/device/demo';
import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
import { DefinitionRegistry } from '$lib/definition/registry';
import { ConfirmStore } from '$lib/state/confirm.svelte';
import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import { FakeNative } from '../../test/fake-native';

async function setup() {
  const native = new FakeNative();
  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  const controller = new KeyboardController({
    registry: new DefinitionRegistry(null, BUILTIN_DEFINITIONS),
    notify: toasts.push,
  });
  await controller.connect(createDemoKeyboard(), { demo: true });
  const store = new ProfilesStore(native);
  await store.load();
  render(ProfilesTab, { props: { controller, store, toasts, confirm } });
  const toast = () => toasts.items.at(-1)?.message;
  await screen.findByRole('navigation', { name: 'Profiles' });
  return { native, toast, confirm };
}

const saveButton = () => screen.getByRole('button', { name: 'Save profiles' });

describe('ProfilesTab', () => {
  it('shows the profile in use and follows changes', async () => {
    const { native } = await setup();
    expect(screen.getByRole('status')).toHaveTextContent('Using Default for Code.exe.');
    native.setStatus({
      app: 'firefox',
      profile: 'Browsing',
      problems: ['Profile lighting: nope', 'Key bindings are off: no access'],
    });
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent('Using Browsing for firefox.'),
    );
    expect(screen.getByText('Profile lighting: nope')).toBeInTheDocument();
    expect(screen.getByText('Key bindings are off: no access')).toBeInTheDocument();

    native.setStatus({ resting: true });
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Resting'));
  });

  it('pauses and resumes profiles', async () => {
    const { native, toast } = await setup();
    const pause = screen.getByLabelText<HTMLInputElement>('Pause');
    await fireEvent.click(pause);
    await waitFor(() => expect(native.profiles.paused).toBe(true));
    expect(screen.getByRole('status')).toHaveTextContent('Paused');

    native.rejectSave = 'cannot write the settings file';
    await fireEvent.click(pause);
    await waitFor(() => expect(toast()).toBe('cannot write the settings file'));
    expect(pause.checked).toBe(true);
    expect(native.profiles.paused).toBe(true);
  });

  it('creates an app profile with a recorded shortcut and saves it', async () => {
    const { native, toast } = await setup();
    expect(saveButton()).toBeDisabled();

    await fireEvent.click(screen.getByRole('button', { name: '+ firefox' }));
    expect(screen.getByLabelText('Name')).toHaveValue('firefox');
    expect(screen.queryByRole('button', { name: '+ firefox' })).not.toBeInTheDocument();

    await fireEvent.input(screen.getByLabelText('App to add'), { target: { value: 'Code.exe' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add app' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Remove firefox' }));

    await fireEvent.click(screen.getByRole('button', { name: 'Add key' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Record key 1' }));
    const trigger = screen.getByLabelText('Key or shortcut');
    expect(trigger).toHaveAttribute('placeholder', 'Press keys…');
    await fireEvent.keyDown(trigger, { key: 'Escape', code: 'Escape' });
    expect(trigger).toHaveValue('');
    expect(trigger).not.toHaveAttribute('placeholder', 'Press keys…');
    await fireEvent.click(screen.getByRole('button', { name: 'Record key 1' }));
    await fireEvent.keyDown(trigger, { code: 'ShiftLeft', shiftKey: true });
    await fireEvent.keyDown(trigger, { code: 'KeyM', ctrlKey: true, shiftKey: true });
    expect(trigger).toHaveValue('Ctrl+Shift+M');
    await fireEvent.input(screen.getByLabelText('Action value'), {
      target: { value: 'Hello{KC_ENT}' },
    });

    expect(screen.getByText('Unsaved changes')).toBeInTheDocument();
    await fireEvent.click(saveButton());
    await waitFor(() => expect(toast()).toBe('Profiles saved.'));
    expect(native.profiles.profiles[1]).toEqual({
      name: 'firefox',
      apps: ['Code.exe'],
      bindings: [{ trigger: 'Ctrl+Shift+M', action: 'macro', value: 'Hello{KC_ENT}' }],
      lighting: [],
    });
    expect(saveButton()).toBeDisabled();
  });

  it('explains why profiles could not be saved and can revert', async () => {
    const { native, toast } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New profile' }));
    expect(screen.getByText(/only one profile can have none/)).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Add key' }));
    await fireEvent.change(screen.getByLabelText('Action'), { target: { value: 'run' } });
    native.rejectSave = 'profile "New profile": the command is empty';
    await fireEvent.click(saveButton());
    await waitFor(() =>
      expect(toast()).toBe('Could not save profiles: profile "New profile": the command is empty'),
    );

    await fireEvent.click(screen.getByRole('button', { name: 'Remove key' }));
    expect(screen.getByText('No keys changed.')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Revert' }));
    expect(screen.getByLabelText('Name')).toHaveValue('Default');
    expect(
      within(screen.getByRole('navigation')).queryByText('New profile', { selector: '.name' }),
    ).toBeNull();
    expect(saveButton()).toBeDisabled();
  });

  it('captures the current lighting for a profile', async () => {
    await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Use current lighting' }));
    expect(screen.getByText(/brightness \d+%/)).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Clear lighting' }));
    expect(screen.getByText("The keyboard's own lighting.")).toBeInTheDocument();
  });

  it('deletes a profile after asking', async () => {
    const { confirm } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: '+ Code.exe' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Delete profile' }));
    expect(confirm.current?.title).toBe('Delete "Code"?');
    confirm.answer(true);
    await waitFor(() => expect(screen.getByLabelText('Name')).toHaveValue('Default'));
  });
});
