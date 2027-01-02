import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { connectedDemo } from '../../test/controller';
import KeymapTab from './KeymapTab.svelte';

async function setup() {
  const demo = await connectedDemo();
  const { controller, plugins, toasts } = demo;
  render(KeymapTab, { props: { controller, plugins, toasts } });
  return demo;
}

describe('KeymapTab', () => {
  it('assigns a keycode from the picker and advances to the next key', async () => {
    const { device } = await setup();

    const key = screen.getByTestId('key-0-1');
    await fireEvent.click(key);
    expect(key).toHaveAttribute('aria-pressed', 'true');

    await fireEvent.input(screen.getByLabelText('Search keycodes'), {
      target: { value: 'KC_HOME' },
    });
    const picker = screen.getByRole('group', { name: 'Keycodes' });
    await fireEvent.click(within(picker).getByRole('button', { name: /^KC_HOME/ }));

    await waitFor(() => expect(device.keymap[0]?.[0]?.[1]).toBe(0x4a));
    expect(screen.getByTestId('key-0-1')).toHaveAttribute('aria-pressed', 'false');
    expect(screen.getByTestId('key-0-2')).toHaveAttribute('aria-pressed', 'true');
  });

  it('switches layers', async () => {
    await setup();
    const before = screen.getByTestId('key-0-1').getAttribute('aria-label');
    await fireEvent.click(screen.getByRole('button', { name: 'Layer 1' }));
    expect(screen.getByRole('button', { name: 'Layer 1' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByTestId('key-0-1').getAttribute('aria-label')).not.toBe(before);
  });

  it('assigns keys by pressing them on the computer keyboard', async () => {
    const { device } = await setup();
    await fireEvent.click(screen.getByLabelText('Assign by pressing keys'));
    await fireEvent.click(screen.getByTestId('key-1-1'));
    await fireEvent.keyDown(window, { code: 'KeyB', key: 'b' });
    await waitFor(() => expect(device.keymap[0]?.[1]?.[1]).toBe(0x05));
  });

  it('swaps two keys, and takes it back', async () => {
    const { device } = await setup();
    const keys = () => [device.keymap[0]?.[1]?.[1], device.keymap[0]?.[2]?.[3]];
    const before = keys();
    const undo = screen.getByRole('button', { name: 'Undo' });
    const swap = screen.getByRole('button', { name: 'Swap' });
    expect(undo).toBeDisabled();
    expect(swap).toBeDisabled();
    await fireEvent.click(screen.getByTestId('key-1-1'));
    await fireEvent.click(swap);
    expect(screen.getByText(/trade places with\.$/)).toBeInTheDocument();
    await fireEvent.click(screen.getByTestId('key-2-3'));
    await waitFor(() => expect(keys()).toEqual(before.toReversed()));

    await fireEvent.click(undo);
    await waitFor(() => expect(keys()).toEqual(before));
    expect(undo).toBeDisabled();
    await fireEvent.click(screen.getByRole('button', { name: 'Redo' }));
    await waitFor(() => expect(keys()).toEqual(before.toReversed()));
    await fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', ctrlKey: true });
    await waitFor(() => expect(keys()).toEqual(before));
    await fireEvent.keyDown(window, { key: 'Z', code: 'KeyZ', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(keys()).toEqual(before.toReversed()));
    // In a text box it belongs to the text.
    const search = screen.getByLabelText('Search keycodes');
    await fireEvent.keyDown(search, { key: 'z', code: 'KeyZ', ctrlKey: true });
    expect(undo).toBeEnabled();
  });

  it('copies a layer and shows the copy', async () => {
    const { device } = await setup();
    const before = structuredClone(device.keymap[2]);
    await fireEvent.change(screen.getByLabelText('Copy layer 0 to'), { target: { value: '2' } });
    expect(screen.getByRole('button', { name: 'Layer 2' })).toHaveAttribute('aria-pressed', 'true');
    await waitFor(() => expect(device.keymap[2]).toEqual(device.keymap[0]));
    await fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(device.keymap[2]).toEqual(before));
  });

  it('builds advanced keycodes', async () => {
    const { device } = await setup();
    await fireEvent.click(screen.getByTestId('key-2-0'));
    await fireEvent.click(screen.getByRole('button', { name: 'Advanced' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Layer-tap' }));
    expect(screen.getByText('LT(1,KC_A)')).toBeInTheDocument();
    await fireEvent.click(screen.getAllByRole('button', { name: 'Assign' })[0]!);
    await waitFor(() => expect(device.keymap[0]?.[2]?.[0]).toBe(0x4104));
  });

  it('accepts typed keycode expressions and reports errors', async () => {
    const { device } = await setup();
    await fireEvent.click(screen.getByTestId('key-3-0'));
    await fireEvent.click(screen.getByRole('button', { name: 'Advanced' }));

    const input = screen.getByLabelText('Keycode expression');
    await fireEvent.input(input, { target: { value: 'NOPE(1)' } });
    await fireEvent.submit(input.closest('form')!);
    expect(screen.getByRole('alert')).toHaveTextContent('Unknown function');

    await fireEvent.input(input, { target: { value: 'MO(2)' } });
    await fireEvent.submit(input.closest('form')!);
    await waitFor(() => expect(device.keymap[0]?.[3]?.[0]).toBe(0x5222));
  });

  it('names the layers the maker made', async () => {
    await setup();
    const mac = screen.getByRole('button', { name: 'Layer 3' });
    expect(mac).toHaveTextContent('Layer 3 Mac Fn');
    expect(mac).toHaveAccessibleDescription('Mac Fn');
  });

  it('points at likely mistakes in the keymap', async () => {
    const { controller } = await setup();
    expect(screen.queryByText(/may be a mistake/)).not.toBeInTheDocument();
    await controller.setKeycode(1, 2, 7, controller.codec!.parse('MC_9'));
    await screen.findByText('One thing in this keymap may be a mistake');
    const list = screen.getByRole('list', { name: 'Possible mistakes', hidden: true });
    await fireEvent.click(within(list).getByText('M9 on layer 1 plays an empty macro.'));
    expect(screen.getByRole('button', { name: 'Layer 1' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByTestId('key-2-7')).toHaveAttribute('aria-pressed', 'true');
    // Without a key to show, it shows the layer.
    await controller.setKeycode(0, 0, 13, controller.codec!.parse('KC_A'));
    await fireEvent.click(await within(list).findByText('Layer 0 has no Backspace key.'));
    expect(screen.getByRole('button', { name: 'Layer 0' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.queryByRole('button', { pressed: true, name: /^KC_/ })).not.toBeInTheDocument();
  });

  it('prints each layer that has something on it', async () => {
    let titles: (string | null)[] = [];
    const print = vi.fn(() => {
      const printed = screen.getAllByRole('heading', { name: /^Layer/, hidden: true });
      titles = printed.map((title) => title.textContent);
    });
    vi.stubGlobal('print', print);
    const { controller } = await setup();
    const button = screen.getByRole('button', { name: 'Print…' });
    await fireEvent.click(button);
    await waitFor(() => expect(print).toHaveBeenCalledOnce());
    expect(titles).toEqual(['Layer 0 · Windows', 'Layer 1 · Windows Fn']);

    await controller.setKeycode(3, 2, 1, controller.codec!.parse('KC_F13'));
    await fireEvent.click(button);
    await waitFor(() => expect(print).toHaveBeenCalledTimes(2));
    expect(titles[2]).toBe('Layer 3 · Mac Fn');
    const keyboard = screen.getByRole('group', { name: 'Layer 3 · Mac Fn', hidden: true });
    expect(keyboard).toHaveTextContent('F13');
    vi.unstubAllGlobals();
  });

  it('lists hidden matrix positions so they stay editable', async () => {
    await setup();
    expect(screen.getByText('Hidden matrix positions')).toBeInTheDocument();
    expect(screen.getByTestId('key-5-14')).toBeInTheDocument();
  });
});
