import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import App from '../../App.svelte';
import { createDemoKeyboard } from '$lib/device/demo';
import { FakeNative } from '../../test/fake-native';
import { played } from '../../test/cable';
import { GERMAN, nut65Keyboard } from '../../test/fixtures';

describe('the app itself', () => {
  it('tells once how it starts and quits', async () => {
    const native = new FakeNative();
    const { unmount } = render(App, { props: { native } });
    const card = await screen.findByRole('region', { name: 'How the app starts and quits' });
    expect(card).toHaveTextContent('keeps running in the background');
    const login = within(card).getByRole('switch', { name: 'Start at login' });
    expect(login).toBeChecked();
    await fireEvent.click(login);
    await waitFor(() => expect(native.startsAtLogin).toBe(false));

    // The one in the settings is the same, and so is the one in the tray.
    await fireEvent.click(screen.getByRole('tab', { name: 'Settings' }));
    const app = await screen.findByRole('region', { name: 'App' });
    const other = within(app).getByRole('switch', { name: 'Start at login' });
    expect(other).not.toBeChecked();
    await native.startAtLogin(true);
    await waitFor(() => expect(other).toBeChecked());
    expect(login).toBeChecked();
    native.rejectSave = 'the registry is locked';
    await fireEvent.click(other);
    expect(await screen.findByText(/the registry is locked/)).toBeInTheDocument();
    expect(other).toBeChecked();

    await fireEvent.click(within(card).getByRole('button', { name: 'Got it' }));
    expect(card).not.toBeInTheDocument();
    unmount();
    render(App, { props: { native } });
    await fireEvent.click(screen.getByRole('tab', { name: 'Settings' }));
    expect(await screen.findByText('Version 1.2.3')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Got it' })).not.toBeInTheDocument();
  });

  it('comes first in the settings, and the keyboard folded away last', async () => {
    const native = new FakeNative();
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Settings' }));
    await screen.findByRole('region', { name: 'App' });
    const titles = () =>
      within(screen.getByRole('tabpanel'))
        .getAllByRole('heading', { level: 2 })
        .map((title) => title.textContent);
    const others = ['App', 'Backup', 'Does everything work here?'];
    expect(titles()).toEqual([...others, 'Keyboards']);
    expect(screen.getByText(/more once a keyboard is connected/)).toBeVisible();

    native.plug(createDemoKeyboard());
    await waitFor(() => expect(titles()).toEqual([...others, 'This keyboard']));
    const backup = screen.getByRole('region', { name: 'Backup' });
    expect(within(backup).getByRole('region', { name: 'Restore points' })).toBeVisible();
    const id = screen.getByText('0x342D / 0xE51A');
    expect(id).not.toBeVisible();
    await fireEvent.click(screen.getByText('This keyboard'));
    expect(id).toBeVisible();
    expect(screen.getByRole('button', { name: 'Factory reset' })).toBeVisible();
  });

  /** Begins to type the name of a profile. */
  async function typeName(native: FakeNative) {
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    await fireEvent.input(await screen.findByLabelText('Name'), { target: { value: 'Mine' } });
    await waitFor(() => expect(native.unsaved).toBe(true));
  }

  it('saves what is being typed when it quits from the tray, and asks nothing', async () => {
    const native = new FakeNative();
    await typeName(native);
    native.quitFromTray();
    await waitFor(() => expect(native.running).toBe(false));
    expect(native.heard).toBe(1);
    expect(native.profiles.profiles[0]?.name).toBe('Mine');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('asks before quitting loses what could not be saved', async () => {
    const native = new FakeNative();
    await typeName(native);
    native.rejectSave = 'the disk is full';
    native.quitFromTray();
    const question = await screen.findByRole('dialog');
    expect(question).toHaveTextContent('Quit without saving?');
    expect(question).toHaveTextContent('could not be saved: the disk is full');
    await fireEvent.click(within(question).getByRole('button', { name: 'Cancel' }));
    expect(native.running).toBe(true);

    // Each time is a new try.
    await fireEvent.click(screen.getByRole('tab', { name: 'Settings' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Quit' }));
    await waitFor(() => expect(native.running).toBe(false));
    expect(native.profiles.profiles[0]?.name).toBe('Mine');
  });

  it('saves a macro of the keyboard that is being typed when it quits, and asks nothing', async () => {
    const native = new FakeNative();
    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    render(App, { props: { native } });
    const type = async (value: string) => {
      const box = await screen.findByLabelText('What M0 types');
      await fireEvent.input(box, { target: { value } });
    };
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Keyboard macros', expanded: false }),
    );
    await fireEvent.click(await screen.findByRole('button', { name: 'New macro' }));
    await type('{KC_NOPE}');
    await waitFor(() => expect(native.unsaved).toBe(true));
    native.quitFromTray();
    // Unless something would be lost.
    const question = await screen.findByRole('dialog');
    expect(question).toHaveTextContent(
      'The keyboard macro M0 is not saved: Unknown key "KC_NOPE". Quitting now loses that.',
    );
    await fireEvent.click(within(question).getByRole('button', { name: 'Cancel' }));
    await type('Thanks!');
    native.quitFromTray();
    await waitFor(() => expect(native.running).toBe(false));
    expect(played(keyboard)).toBe('Thanks!');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('quits at once when everything is saved', async () => {
    const native = new FakeNative();
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Settings' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Quit' }));
    await waitFor(() => expect(native.running).toBe(false));
    expect(native.unsaved).toBe(false);
  });

  it('draws the keys with the layout in use, unless the user prefers a US keyboard', async () => {
    const native = new FakeNative();
    native.legends = GERMAN;
    native.plug(createDemoKeyboard());
    const { unmount } = render(App, { props: { native } });
    const y = () => screen.findByTestId('key-1-6');
    expect(await y()).toHaveTextContent('Z');
    expect(await y()).toHaveAccessibleName('KC_Y: Z (Y on a US keyboard)');

    // Another layout while another window was in front.
    native.legends = { ...GERMAN, 0x1c: ['н', 'Н'] };
    await fireEvent.focus(window);
    await waitFor(async () => expect(await y()).toHaveTextContent('Н'));

    const settings = async () => {
      await fireEvent.click(screen.getByRole('tab', { name: 'Settings' }));
      return screen.findByRole('switch', { name: "Draw the keys with your computer's layout" });
    };
    const box = await settings();
    expect(box).toBeChecked();
    await fireEvent.click(box);
    await fireEvent.click(screen.getByRole('tab', { name: 'Keymap' }));
    expect(await y()).toHaveAccessibleName('KC_Y: Y');
    unmount();
    render(App, { props: { native } });
    expect(await y()).toHaveTextContent('Y');
    await fireEvent.focus(window);
    expect(await settings()).not.toBeChecked();
  });

  it('says why the keys are those of a US keyboard where nobody tells the layout', async () => {
    render(App, { props: { native: new FakeNative() } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Settings' }));
    const app = await screen.findByRole('region', { name: 'App' });
    expect(app).toHaveTextContent('this desktop does not tell which layout is in use');
    expect(within(app).queryByRole('switch', { name: /layout/ })).not.toBeInTheDocument();
  });

  it('has hotkeys say what they did, unless that is turned off', async () => {
    const native = new FakeNative();
    native.labelStatus = { on: true, takesFocus: true };
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Hotkeys' }));
    const label = 'Say on the screen what a hotkey did';
    let box = await screen.findByRole('switch', { name: label });
    expect(box).toBeChecked();
    expect(screen.getByText(/may take the keys away/)).toBeInTheDocument();
    await fireEvent.click(box);
    await waitFor(() => expect(native.labelStatus.on).toBe(false));

    // The one in the settings of the app is the same.
    await fireEvent.click(screen.getByRole('tab', { name: 'Settings' }));
    const app = within(await screen.findByRole('region', { name: 'App' }));
    expect(app.getByRole('switch', { name: label })).not.toBeChecked();
    await fireEvent.click(app.getByRole('switch', { name: label }));
    await waitFor(() => expect(native.labelStatus.on).toBe(true));
    await fireEvent.click(screen.getByRole('tab', { name: 'Hotkeys' }));
    box = await screen.findByRole('switch', { name: label });
    expect(box).toBeChecked();
    await fireEvent.click(box);
    await waitFor(() => expect(box).not.toBeChecked());
    native.rejectSave = 'the disk is full';
    await fireEvent.click(box);
    expect(await screen.findByText(/the disk is full/)).toBeInTheDocument();
    expect(box).not.toBeChecked();
  });
});
