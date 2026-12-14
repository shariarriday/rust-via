import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { createDemoKeyboard } from '$lib/device/demo';
import { connectedDemo } from '../../test/controller';
import LightingTab from './LightingTab.svelte';
import MenuControl from './MenuControl.svelte';

describe('LightingTab', () => {
  it('shows the current lighting values', async () => {
    const { controller } = await connectedDemo();
    render(LightingTab, { props: { controller } });
    expect(screen.getByRole('heading', { name: 'Lighting' })).toBeInTheDocument();
    expect(screen.getByLabelText('Brightness')).toHaveValue('200');
    expect(screen.getByText('78%')).toBeInTheDocument();
    expect(screen.getByLabelText('Effect')).toHaveValue('13');
  });

  it('writes changes to the keyboard and saves them', async () => {
    const { controller, device } = await connectedDemo();
    render(LightingTab, { props: { controller } });
    await fireEvent.input(screen.getByLabelText('Brightness'), { target: { value: '50' } });
    await waitFor(() => expect(device.customValue('3,1')).toEqual([50]));
    await controller.flushPendingWrites();
    expect(device.savedChannels).toContain(3);
  });

  it('hides controls whose showIf condition fails', async () => {
    const { controller } = await connectedDemo();
    render(LightingTab, { props: { controller } });
    expect(screen.getByLabelText('Effect Speed')).toBeInTheDocument();
    await fireEvent.change(screen.getByLabelText('Effect'), { target: { value: '0' } });
    expect(screen.queryByLabelText('Effect Speed')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Color hue')).not.toBeInTheDocument();
  });

  it('edits the colour with hue and saturation sliders', async () => {
    const { controller, device } = await connectedDemo();
    render(LightingTab, { props: { controller } });
    await fireEvent.input(screen.getByLabelText('Color hue'), { target: { value: '10' } });
    await waitFor(() => expect(device.customValue('3,4')).toEqual([10, 255]));
    await fireEvent.input(screen.getByLabelText('Color saturation'), { target: { value: '20' } });
    await waitFor(() => expect(device.customValue('3,4')).toEqual([10, 20]));
  });

  it('previews the lighting and explains the light bar', async () => {
    const { controller } = await connectedDemo();
    render(LightingTab, { props: { controller } });
    expect(screen.getByTestId('preview-effect')).toHaveTextContent('Cycle Left Right');
    expect(screen.getByRole('heading', { name: 'Light bar' })).toBeInTheDocument();
    expect(screen.getByText('Next light bar mode')).toBeInTheDocument();
    expect(screen.getByText('Side light mode switch')).toBeInTheDocument();

    await fireEvent.change(screen.getByLabelText('Effect'), { target: { value: '1' } });
    expect(screen.getByTestId('preview-effect')).toHaveTextContent('Solid Color');
  });

  it('applies colour presets', async () => {
    const { controller, device } = await connectedDemo();
    render(LightingTab, { props: { controller } });
    await fireEvent.click(screen.getByRole('button', { name: 'Green' }));
    await waitFor(() => expect(device.customValue('3,4')).toEqual([85, 255]));
    expect(screen.getByRole('button', { name: 'Green' })).toHaveAttribute('aria-pressed', 'true');

    await fireEvent.click(screen.getByRole('button', { name: 'White' }));
    await waitFor(() => expect(device.customValue('3,4')).toEqual([0, 0]));
    expect(screen.getByRole('button', { name: 'White' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('marks controls the firmware does not support', async () => {
    const device = createDemoKeyboard();
    const { controller } = await connectedDemo(device);
    render(MenuControl, {
      props: {
        control: {
          kind: 'control',
          id: 'x',
          label: 'Mystery',
          type: 'toggle',
          command: [0, 1],
          width: 1,
          min: 0,
          max: 1,
          choices: [
            { label: 'Off', value: 0 },
            { label: 'On', value: 1 },
          ],
          showIf: null,
        },
        value: undefined,
        unsupported: true,
        codec: controller.codec,
        onchange: () => undefined,
      },
    });
    expect(screen.getByRole('switch')).toBeDisabled();
    expect(screen.getByText(/Not available/)).toBeInTheDocument();
  });
});
