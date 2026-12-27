import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { decodeMacroBuffer } from '$lib/macros/buffer';
import { connectedDemo } from '../../test/controller';
import ConfirmDialog from '../common/ConfirmDialog.svelte';
import MacrosTab from './MacrosTab.svelte';

describe('MacrosTab', () => {
  it('shows the stored macros as text', async () => {
    const { controller, toasts, confirm } = await connectedDemo();
    render(MacrosTab, { props: { controller, toasts, confirm } });
    expect(screen.getByLabelText('Macro 0 text')).toHaveValue('Hello from my NUT65!{KC_ENT}');
    await fireEvent.click(screen.getByRole('button', { name: /^M1\s/ }));
    expect(screen.getByLabelText('Macro 1 text')).toHaveValue('{KC_LCTL,KC_LSFT,KC_ESC}');
  });

  it('saves edited macros to the keyboard', async () => {
    const { controller, device, toasts, confirm } = await connectedDemo();
    render(MacrosTab, { props: { controller, toasts, confirm } });
    const save = screen.getByRole('button', { name: 'Save macros' });
    expect(save).toBeDisabled();

    await fireEvent.input(screen.getByLabelText('Macro 0 text'), {
      target: { value: 'Bye{100}{KC_ENT}' },
    });
    expect(save).toBeEnabled();
    await fireEvent.click(save);

    await waitFor(() =>
      expect(decodeMacroBuffer(device.macroBytes, 1, 12)[0]).toEqual([
        { type: 'text', text: 'Bye' },
        { type: 'delay', ms: 100 },
        { type: 'tap', keycode: 0x28 },
      ]),
    );
    expect(toasts.items.some((toast) => toast.message === 'Macros saved to the keyboard.')).toBe(
      true,
    );
  });

  it('keeps edits when the tab is left, until they are saved or taken back', async () => {
    const { controller, toasts, confirm } = await connectedDemo();
    const props = { controller, toasts, confirm };
    const type = (value: string) =>
      fireEvent.input(screen.getByLabelText('Macro 0 text'), { target: { value } });
    const { unmount } = render(MacrosTab, { props });
    expect(controller.macroDraft).toBeNull();
    await type('Not yet');
    unmount();
    const again = render(MacrosTab, { props });
    expect(screen.getByLabelText('Macro 0 text')).toHaveValue('Not yet');
    await fireEvent.click(screen.getByRole('button', { name: 'Revert' }));
    expect(controller.macroDraft).toBeNull();
    await type('Now');
    await fireEvent.click(screen.getByRole('button', { name: 'Save macros' }));
    await waitFor(() => expect(controller.macroDraft).toBeNull());
    again.unmount();
    render(MacrosTab, { props });
    expect(screen.getByLabelText('Macro 0 text')).toHaveValue('Now');
  });

  it('reports invalid macros and blocks saving', async () => {
    const { controller, toasts, confirm } = await connectedDemo();
    render(MacrosTab, { props: { controller, toasts, confirm } });
    await fireEvent.input(screen.getByLabelText('Macro 0 text'), {
      target: { value: '{KC_NOPE}' },
    });
    expect(screen.getByRole('alert')).toHaveTextContent('Unknown key "KC_NOPE"');
    expect(screen.getByRole('button', { name: 'Save macros' })).toBeDisabled();
    await fireEvent.click(screen.getByRole('button', { name: 'Revert' }));
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('inserts keys and delays at the cursor', async () => {
    const { controller, toasts, confirm } = await connectedDemo();
    render(MacrosTab, { props: { controller, toasts, confirm } });
    await fireEvent.click(screen.getByRole('button', { name: /^M2\s/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Insert key' }));
    await fireEvent.click(screen.getByRole('button', { name: /Insert 100 ms delay/ }));
    expect(screen.getByLabelText('Macro 2 text')).toHaveValue('{KC_ENT}{100}');
  });

  it('clears all macros after confirmation', async () => {
    const { controller, device, toasts, confirm } = await connectedDemo();
    render(ConfirmDialog, { props: { store: confirm } });
    render(MacrosTab, { props: { controller, toasts, confirm } });
    await fireEvent.click(screen.getByRole('button', { name: 'Clear all' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Clear macros' }));
    await waitFor(() => expect(screen.getByLabelText('Macro 0 text')).toHaveValue(''));
    expect(device.macroBytes.every((byte) => byte === 0)).toBe(true);
  });
});
