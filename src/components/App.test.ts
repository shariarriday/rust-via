import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import App from '../App.svelte';
import { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { FakeNative } from '../test/fake-native';
import { nut65Keyboard } from '../test/fixtures';

describe('App', () => {
  it('offers the demo when running in a plain browser', () => {
    render(App, { props: { native: null } });
    expect(screen.getByText('Running in a browser')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Try the demo' })).toBeInTheDocument();
  });

  it('opens the demo keyboard and moves between sections', async () => {
    render(App, { props: { native: null } });
    await fireEvent.click(screen.getByRole('button', { name: 'Try the demo' }));

    const tabs = await screen.findByRole('tablist', { name: 'Sections' });
    expect(
      within(tabs)
        .getAllByRole('tab')
        .map((tab) => tab.textContent?.trim()),
    ).toEqual(['Keymap', 'Lighting', 'Plugins', 'Macros', 'Key tester', 'Settings']);
    expect(screen.getByText('Demo')).toBeInTheDocument();
    expect(screen.getByTestId('key-0-0')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('tab', { name: 'Lighting' }));
    expect(await screen.findByLabelText('Brightness')).toBeInTheDocument();

    await fireEvent.keyDown(screen.getByRole('tab', { name: 'Lighting' }), { key: 'ArrowRight' });
    expect(screen.getByRole('tab', { name: 'Plugins' })).toHaveAttribute('aria-selected', 'true');

    await fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Try the demo' })).toBeInTheDocument(),
    );
  });

  it('connects to the keyboard that is already plugged in', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
    expect(screen.queryByText('Demo')).not.toBeInTheDocument();

    // Per-app profiles live in the desktop app's Rust core.
    await fireEvent.click(screen.getByRole('tab', { name: 'Profiles' }));
    expect(await screen.findByRole('navigation', { name: 'Profiles' })).toBeInTheDocument();
  });

  it('keeps unsaved profile edits while switching tabs', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    await fireEvent.click(await screen.findByRole('button', { name: '+ firefox' }));
    await fireEvent.click(screen.getByRole('tab', { name: 'Lighting' }));
    await fireEvent.click(screen.getByRole('tab', { name: 'Profiles' }));
    expect(screen.getByText('Unsaved changes')).toBeInTheDocument();
    expect(screen.getByLabelText('Name')).toHaveValue('firefox');
  });

  it("reads the keyboard's own lighting again when profiles rest", async () => {
    const native = new FakeNative();
    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Lighting' }));
    const brightness = await screen.findByRole('slider', { name: /brightness/i });
    expect(brightness).toHaveValue('128');

    // A profile's lighting was showing when the app read the keyboard; now it is put back.
    const report = new Uint8Array(32);
    report.set([0x07, 3, 1, 40]);
    await native.viaRequest(report);
    native.setStatus({ resting: true });
    await waitFor(() => expect(brightness).toHaveValue('40'));
  });

  it('follows the keyboard being unplugged and plugged back in', async () => {
    const native = new FakeNative();
    render(App, { props: { native } });
    expect(await screen.findByText(/Waiting for a keyboard/)).toBeInTheDocument();

    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();

    native.unplug();
    expect(await screen.findByText('The keyboard was disconnected.')).toBeInTheDocument();
    expect(screen.getByText(/Waiting for a keyboard/)).toBeInTheDocument();

    native.plug(keyboard);
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('reconnects on request after leaving a keyboard', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard(), 'NUT65');
    render(App, { props: { native } });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Connect NUT65' }));
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('turns every light off with one click, wherever that was asked for', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    const button = await screen.findByRole('button', { name: 'RGB off' });
    await fireEvent.click(button);
    await waitFor(() => expect(button).toHaveAttribute('aria-pressed', 'true'));
    expect((await native.lightsStatus()).off).toBe(true);

    // From the tray or with a hotkey.
    await native.turnLightsOff(false);
    await waitFor(() => expect(button).toHaveAttribute('aria-pressed', 'false'));

    native.rejectSave = 'the keyboard did not answer';
    await fireEvent.click(button);
    expect(await screen.findByText(/the keyboard did not answer/)).toBeInTheDocument();
    expect(button).toHaveAttribute('aria-pressed', 'false');
  });

  it('switches between keyboards that are plugged in', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard(), 'Desk');
    render(App, { props: { native } });
    expect(await screen.findByText('Desk')).toBeInTheDocument();
    expect(screen.queryByLabelText('Keyboard')).not.toBeInTheDocument();

    native.plug(new SimulatedKeyboard({ vendorId: 1, productId: 2, rows: 1, cols: 1 }), 'Other');
    const picker = await screen.findByLabelText('Keyboard');
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
    await fireEvent.change(picker, { target: { value: 'fake:1:2' } });
    expect(await screen.findByText('Unknown keyboard')).toBeInTheDocument();
    expect(screen.queryByText('The keyboard was disconnected.')).not.toBeInTheDocument();
    await fireEvent.change(picker, { target: { value: 'fake:13357:58650' } });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('asks for a definition when the keyboard is unknown', async () => {
    const native = new FakeNative();
    native.plug(new SimulatedKeyboard({ vendorId: 1, productId: 2, rows: 1, cols: 1 }), 'Mystery');
    render(App, { props: { native } });
    expect(await screen.findByText('Unknown keyboard')).toBeInTheDocument();
    expect(screen.getByText('Mystery')).toBeInTheDocument();

    const definition = {
      name: 'Mystery board',
      vendorId: '0x0001',
      productId: '0x0002',
      matrix: { rows: 1, cols: 1 },
      layouts: { keymap: [['0,0']] },
      menus: [],
    };
    await fireEvent.change(screen.getByLabelText(/Load VIA definition/), {
      target: { files: [new File([JSON.stringify(definition)], 'mystery.json')] },
    });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });
});
