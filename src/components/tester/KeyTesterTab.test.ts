import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { nut65Keyboard } from '../../test/fixtures';
import { connectedDemo } from '../../test/controller';
import { Command } from '$lib/via/constants';
import KeyTesterTab from './KeyTesterTab.svelte';

describe('KeyTesterTab', () => {
  it('lights up pressed keys and counts tested ones', async () => {
    const { controller, device } = await connectedDemo();
    render(KeyTesterTab, { props: { controller, intervalMs: 1 } });
    expect(screen.getByTestId('tested-count')).toHaveTextContent('0');

    device.setSwitch(1, 1, true);
    await waitFor(() => expect(screen.getByTestId('tester-1-1').className).toContain('pressed'));
    device.setSwitch(1, 1, false);
    await waitFor(() =>
      expect(screen.getByTestId('tester-1-1').className).not.toContain('pressed'),
    );
    expect(screen.getByTestId('tester-1-1').className).toContain('tested');
    expect(screen.getByTestId('tested-count')).toHaveTextContent('1');

    await fireEvent.click(screen.getByRole('button', { name: 'Reset' }));
    expect(screen.getByTestId('tested-count')).toHaveTextContent('0');
  });

  it('mirrors the computer keyboard in demo mode', async () => {
    const { controller } = await connectedDemo();
    render(KeyTesterTab, { props: { controller, intervalMs: 1 } });
    await fireEvent.keyDown(window, { code: 'KeyA' });
    await waitFor(() => expect(screen.getByTestId('tester-2-1').className).toContain('pressed'));
    await fireEvent.keyUp(window, { code: 'KeyA' });
    await waitFor(() => expect(screen.getByTestId('tested-count')).toHaveTextContent('1'));
  });

  it('explains when the firmware cannot report key presses', async () => {
    const { controller } = await connectedDemo(
      nut65Keyboard({ unsupportedCommands: [Command.GetKeyboardValue] }),
    );
    render(KeyTesterTab, { props: { controller, intervalMs: 1 } });
    expect(await screen.findByRole('alert')).toHaveTextContent('does not support');
  });
});
