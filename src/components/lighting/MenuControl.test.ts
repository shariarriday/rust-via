import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { MenuControl as Control } from '$lib/definition/menus';
import { KeycodeCodec } from '$lib/keycodes/codec';
import MenuControl from './MenuControl.svelte';

const codec = new KeycodeCodec({ protocolVersion: 12 });

function control(partial: Partial<Control>): Control {
  return {
    kind: 'control',
    id: 'value',
    label: 'Value',
    type: 'range',
    command: [0, 1],
    width: 1,
    min: 0,
    max: 255,
    choices: [],
    showIf: null,
    ...partial,
  };
}

describe('MenuControl', () => {
  it('shows raw numbers for ranges that are not 0-255', () => {
    render(MenuControl, {
      props: { control: control({ max: 1000, width: 2 }), value: [0x01, 0x00], onchange: vi.fn() },
    });
    expect(screen.getByText('256')).toBeInTheDocument();
  });

  it('marks unknown dropdown values and sends the chosen one', async () => {
    const onchange = vi.fn();
    render(MenuControl, {
      props: {
        control: control({
          type: 'dropdown',
          max: 2,
          choices: [
            { label: 'One', value: 1 },
            { label: 'Two', value: 2 },
          ],
        }),
        value: [7],
        onchange,
      },
    });
    expect(screen.getByRole('option', { name: 'Unknown (7)' })).toBeInTheDocument();
    await fireEvent.change(screen.getByLabelText('Value'), { target: { value: '2' } });
    expect(onchange).toHaveBeenCalledWith([2]);
  });

  it('toggles between the configured off and on values', async () => {
    const onchange = vi.fn();
    render(MenuControl, {
      props: {
        control: control({
          type: 'toggle',
          min: 2,
          max: 5,
          choices: [
            { label: 'Off', value: 2 },
            { label: 'On', value: 5 },
          ],
        }),
        value: [2],
        onchange,
      },
    });
    await fireEvent.click(screen.getByRole('switch'));
    expect(onchange).toHaveBeenCalledWith([5]);
  });

  it('sends a button value', async () => {
    const onchange = vi.fn();
    render(MenuControl, {
      props: {
        control: control({
          type: 'button',
          label: 'Pair',
          max: 3,
          choices: [{ label: 'Pair', value: 3 }],
        }),
        value: [0],
        onchange,
      },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Pair' }));
    expect(onchange).toHaveBeenCalledWith([3]);
  });

  it('edits keycode values', async () => {
    const onchange = vi.fn();
    render(MenuControl, {
      props: {
        control: control({ type: 'keycode', width: 2, max: 0xffff }),
        value: [0x00, 0x04],
        codec,
        onchange,
      },
    });
    expect(screen.getByText('KC_A')).toBeInTheDocument();
    const input = screen.getByLabelText('Value');
    await fireEvent.input(input, { target: { value: 'KC_NOPE' } });
    await fireEvent.submit(input.closest('form')!);
    expect(screen.getByText(/Unknown keycode/)).toBeInTheDocument();
    await fireEvent.input(input, { target: { value: 'MO(1)' } });
    await fireEvent.submit(input.closest('form')!);
    expect(onchange).toHaveBeenCalledWith([0x52, 0x21]);
  });

  it('sets the colour from the colour picker', async () => {
    const onchange = vi.fn();
    render(MenuControl, {
      props: { control: control({ type: 'color', width: 2 }), value: [0, 255], onchange },
    });
    await fireEvent.input(screen.getByLabelText('Value colour'), { target: { value: '#00ff00' } });
    expect(onchange).toHaveBeenCalledWith([85, 255]);
  });
});
