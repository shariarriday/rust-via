import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { FakeNative } from '../../test/fake-native';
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

  it('counts key presses only when asked to', async () => {
    const { controller } = await connectedDemo();
    const typing = new FakeNative();
    render(KeyTesterTab, { props: { controller, intervalMs: 1, typing } });
    const count = await screen.findByRole('switch', { name: 'Count key presses' });
    expect(count).not.toBeChecked();
    await fireEvent.click(count);
    expect(await screen.findByText(/Nothing counted yet/)).toBeInTheDocument();

    // A and S; A bounces.
    typing.typing = {
      enabled: true,
      since: 1,
      presses: { 4: 1200, 22: 1 },
      chatter: { 4: 9 },
      fix: false,
    };
    await fireEvent.click(count);
    const use = await screen.findByRole('group', { name: 'Key use' });
    expect(use.querySelector('[title="A: 1,200 presses"]')).not.toBeNull();
    expect(use.querySelector('[title="S: 1 press"]')).not.toBeNull();
    expect(screen.getByRole('list', { name: 'Keys that fire twice' })).toHaveTextContent(
      'A: 9 of 1,200 presses',
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Forget them' }));
    await waitFor(() => expect(screen.queryByRole('group', { name: 'Key use' })).toBeNull());
    const fix = screen.getByLabelText(/Ignore the second press/);
    await fireEvent.click(fix);
    await waitFor(() => expect(typing.typing.fix).toBe(true));
    expect(fix).toBeChecked();
    typing.rejectSave = 'cannot write the file';
    await fireEvent.click(count);
    expect(await screen.findByRole('alert')).toHaveTextContent('cannot write the file');
  });

  it('explains when the firmware cannot report key presses', async () => {
    const { controller } = await connectedDemo(
      nut65Keyboard({ unsupportedCommands: [Command.GetKeyboardValue] }),
    );
    render(KeyTesterTab, { props: { controller, intervalMs: 1 } });
    expect(await screen.findByRole('alert')).toHaveTextContent('does not support');
  });
});
