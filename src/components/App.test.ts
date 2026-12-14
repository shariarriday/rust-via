import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { InstallPrompt } from '$lib/state/install.svelte';
import { FakeHid, FakeHidDevice } from '../test/fake-hid';
import { nut65Keyboard } from '../test/fixtures';

describe('App', () => {
  it('explains when WebHID is unavailable and still offers the demo', () => {
    render(App, { props: { hid: null } });
    expect(screen.getByText(/cannot talk to keyboards/i)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Connect keyboard' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Try the demo' })).toBeInTheDocument();
  });

  it('opens the demo keyboard and moves between sections', async () => {
    render(App, { props: { hid: null } });
    await fireEvent.click(screen.getByRole('button', { name: 'Try the demo' }));

    const tabs = await screen.findByRole('tablist', { name: 'Sections' });
    expect(
      within(tabs)
        .getAllByRole('tab')
        .map((tab) => tab.textContent?.trim()),
    ).toEqual(['Keymap', 'Lighting', 'Macros', 'Key tester', 'Settings']);
    expect(screen.getByText('Demo')).toBeInTheDocument();
    expect(screen.getByTestId('key-0-0')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('tab', { name: 'Lighting' }));
    expect(await screen.findByLabelText('Brightness')).toBeInTheDocument();

    await fireEvent.keyDown(screen.getByRole('tab', { name: 'Lighting' }), { key: 'ArrowRight' });
    expect(screen.getByRole('tab', { name: 'Macros' })).toHaveAttribute('aria-selected', 'true');

    await fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Try the demo' })).toBeInTheDocument(),
    );
  });

  it('connects to a keyboard chosen in the browser dialog', async () => {
    const hid = new FakeHid();
    hid.chooserResult = [new FakeHidDevice(nut65Keyboard())];
    render(App, { props: { hid: hid.asHid() } });
    await fireEvent.click(screen.getByRole('button', { name: 'Connect keyboard' }));
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
    expect(screen.queryByText('Demo')).not.toBeInTheDocument();
  });

  it('reconnects automatically and notices when the keyboard is unplugged', async () => {
    const hid = new FakeHid();
    const device = new FakeHidDevice(nut65Keyboard());
    hid.granted = [device];
    render(App, { props: { hid: hid.asHid() } });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();

    hid.emit('disconnect', device);
    expect(await screen.findByText('The keyboard was disconnected.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Connect keyboard' })).toBeInTheDocument();

    hid.emit('connect', device);
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('asks for a definition when the keyboard is unknown', async () => {
    const hid = new FakeHid();
    const keyboard = new SimulatedKeyboard({ vendorId: 1, productId: 2, rows: 1, cols: 1 });
    hid.granted = [new FakeHidDevice(keyboard, { productName: 'Mystery' })];
    render(App, { props: { hid: hid.asHid() } });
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

  it('offers to install the app when the browser allows it', async () => {
    const win = new EventTarget() as unknown as Window;
    const install = new InstallPrompt(win);
    render(App, { props: { hid: null, install } });
    expect(screen.queryByRole('button', { name: 'Install app' })).not.toBeInTheDocument();

    const offer = (prompt: () => Promise<void>) => {
      const event = new Event('beforeinstallprompt', { cancelable: true });
      Object.assign(event, { prompt, userChoice: Promise.resolve({ outcome: 'accepted' }) });
      win.dispatchEvent(event);
    };

    offer(() => Promise.reject(new Error('Not now')));
    await fireEvent.click(await screen.findByRole('button', { name: 'Install app' }));
    expect(await screen.findByText('Install failed: Not now')).toBeInTheDocument();

    const prompt = vi.fn(() => Promise.resolve());
    offer(prompt);
    await fireEvent.click(await screen.findByRole('button', { name: 'Install app' }));
    expect(prompt).toHaveBeenCalledOnce();
    expect(await screen.findByText(/^Installed\./)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Install app' })).not.toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Install it as an app' })).not.toBeInTheDocument();
  });
});
