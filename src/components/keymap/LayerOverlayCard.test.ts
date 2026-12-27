import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { createDemoKeyboard } from '$lib/device/demo';
import type { LayerOverlaySettings } from '$lib/layers/model';
import { connectedDemo } from '../../test/controller';
import { FakeNative } from '../../test/fake-native';
import KeymapTab from './KeymapTab.svelte';

const SETTINGS: LayerOverlaySettings = {
  vendorId: 0x342d,
  productId: 0xe51a,
  rows: 6,
  cols: 15,
  enabled: true,
  delay: 250,
  base: 0,
};

async function setup(native = new FakeNative(), demo = false) {
  const { controller, plugins, toasts } = await connectedDemo();
  if (!demo) await controller.connect(createDemoKeyboard());
  render(KeymapTab, { props: { controller, plugins, toasts, native } });
  return native;
}

const card = () => screen.findByRole('region', { name: 'Layers on the screen' });

describe('LayerOverlayCard', () => {
  it('is off until it is turned on for this keyboard', async () => {
    const native = await setup();
    const inside = within(await card());
    const toggle = inside.getByRole('switch', { name: 'Show a layer while its key is held' });
    expect(toggle).not.toBeChecked();
    expect(inside.queryByLabelText('Base layer')).not.toBeInTheDocument();
    await fireEvent.click(toggle);
    await waitFor(() => expect(native.layers.settings).toEqual(SETTINGS));

    const base = inside.getByLabelText('Base layer');
    expect(within(base).getByRole('option', { name: 'Layer 2 · Mac' })).toBeInTheDocument();
    await fireEvent.change(base, { target: { value: '2' } });
    await fireEvent.input(inside.getByRole('slider'), { target: { value: '400' } });
    await waitFor(() => {
      expect(native.layers.settings).toEqual({ ...SETTINGS, base: 2, delay: 400 });
    });
  });

  it('says why settings were refused', async () => {
    const native = await setup();
    native.rejectSave = 'the wait must be 0 to 2000 ms';
    await fireEvent.click(within(await card()).getByRole('switch'));
    expect(await screen.findByRole('alert')).toHaveTextContent('the wait must be 0 to 2000 ms');
  });

  it('says when the firmware does not tell which keys are down', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    try {
      const native = new FakeNative();
      native.layers = { settings: SETTINGS, problem: null };
      await setup(native);
      expect(within(await card()).getByRole('switch')).toBeChecked();
      expect(screen.queryByRole('alert')).not.toBeInTheDocument();
      // Found out while another window was in front.
      native.layers = { settings: SETTINGS, problem: 'This firmware does not tell.' };
      await vi.advanceTimersByTimeAsync(2000);
      expect(await screen.findByRole('alert')).toHaveTextContent('This firmware does not tell.');
    } finally {
      vi.useRealTimers();
    }
  });

  it('is not there for the demo, which the core does not know', async () => {
    await setup(new FakeNative(), true);
    await Promise.resolve();
    expect(screen.queryByRole('region', { name: 'Layers on the screen' })).not.toBeInTheDocument();
  });
});
