import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../../App.svelte';
import type { CheckLine } from '$lib/app/model';
import { FakeNative } from '../../test/fake-native';

const line = (name: string, state: CheckLine['state'], text = '', help: CheckLine['help'] = null) =>
  ({ name, state, text, help }) satisfies CheckLine;

const keyboard = { path: '/dev/hidraw3', vendorId: 0x342d, productId: 0xe51a, name: 'NUT65' };

async function setup(checked: CheckLine[]) {
  const native = new FakeNative();
  native.checked = checked;
  const view = render(App, { props: { native } });
  await fireEvent.click(await screen.findByRole('tab', { name: 'Settings' }));
  const card = within(await screen.findByRole('region', { name: 'Does everything work here?' }));
  const check = (name = 'Check everything') => fireEvent.click(card.getByRole('button', { name }));
  const part = (name: string) => card.getByText(name, { selector: 'strong' }).closest('li')!;
  return { native, card, check, part, ...view };
}

describe('the list of what works', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('is looked up when asked for, and follows what is found out', async () => {
    const waiting = line('Key presses', 'unchecked', 'Press any key.');
    const { native, card, check, part, unmount } = await setup([
      line('Clipboard', 'checking'),
      waiting,
    ]);
    expect(card.queryByRole('list')).not.toBeInTheDocument();
    expect(native.checks).toBe(0);
    await check();
    expect(await card.findByRole('status')).toHaveTextContent('Checking…');
    expect(part('Key presses')).toHaveTextContent('Not checked Press any key.');

    native.checked = [line('Clipboard', 'fails', 'Another program holds it.'), waiting];
    await waitFor(() => expect(part('Clipboard')).toHaveTextContent('Does not work'));
    expect(card.getByRole('status')).toHaveTextContent('One part does not work.');
    native.checked = [line('Clipboard', 'works'), line('Key presses', 'works', 'A key came.')];
    await waitFor(() => expect(part('Key presses')).toHaveTextContent('Works A key came.'));
    expect(card.getByRole('status')).toHaveTextContent('Everything you use works.');

    expect(native.checks).toBe(1);
    await check('Check again');
    await waitFor(() => expect(native.checks).toBe(2));

    const ask = vi.spyOn(native, 'checkEverything');
    unmount();
    await new Promise((resolve) => setTimeout(resolve, 700));
    expect(ask).not.toHaveBeenCalled();
  });

  it('has the help that a refused keyboard and unread keys need', async () => {
    const refusal = { keyboard, reason: 'Permission denied', system: 'linux' as const };
    const { check, part } = await setup([
      line('Keyboard', 'fails', 'It may not be opened.', { access: refusal }),
      line('Key presses', 'fails', 'It may not be read.', { rule: keyboard }),
      line('Light bar', 'unused'),
    ]);
    await check();
    await waitFor(() => expect(part('Keyboard')).toHaveTextContent('Permission denied'));
    for (const name of ['Keyboard', 'Key presses'])
      expect(part(name)).toHaveTextContent('ATTRS{idProduct}=="e51a"');
    expect(part('Light bar')).toHaveTextContent('Not used');
  });

  it('shows a problem report before it is copied', async () => {
    const writeText = vi.fn(async (_text: string) => {});
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    const { native, card, check } = await setup([line('Clipboard', 'works')]);
    await check();
    const write = async () =>
      fireEvent.click(await card.findByRole('button', { name: 'Copy a problem report…' }));
    await write();
    expect(await card.findByLabelText('Problem report')).toHaveValue(native.report);
    expect(writeText).not.toHaveBeenCalled();
    await fireEvent.click(card.getByRole('button', { name: 'Copy' }));
    expect(writeText).toHaveBeenCalledWith(native.report);
    expect(await card.findByText('Copied.')).toBeInTheDocument();
    // Another report, which is not on the clipboard.
    native.report = 'rust-via 1.2.3\nOther problems: some';
    await write();
    await waitFor(() => expect(card.queryByText('Copied.')).not.toBeInTheDocument());
  });
});
