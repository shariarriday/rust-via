import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { Journal } from '$lib/macros/journal';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { played } from '../../test/cable';
import { connectedDemo } from '../../test/controller';
import { FakeNative } from '../../test/fake-native';
import { MemoryStorage, nut65Keyboard } from '../../test/fixtures';
import { leave } from '../../test/leave';
import KeymapTab from './KeymapTab.svelte';

async function setup(
  device?: Parameters<typeof connectedDemo>[0],
  isDesktop = true,
  storage?: MemoryStorage,
) {
  const demo = await connectedDemo(device, storage && { demo: false, storage });
  const { controller, plugins, toasts } = demo;
  const profiles = isDesktop ? new ProfilesStore(new FakeNative()) : null;
  render(KeymapTab, { props: { controller, plugins, toasts, profiles } });
  return { ...demo, macros: controller.macroMemory };
}

const card = () => within(screen.getByRole('region', { name: 'Keyboard macros' }));
const fold = () => card().getByRole('button', { name: 'Keyboard macros' });
const line = (index: number) => card().getByRole('button', { name: new RegExp(`^M${index} `) });
const lines = () =>
  card()
    .queryAllByRole('listitem')
    .map((one) => one.textContent?.replace(/\s+/g, ' ').trim())
    .filter((text) => /^M\d/.test(text ?? ''));
const box = (index: number) => card().getByLabelText<HTMLTextAreaElement>(`What M${index} types`);
const type = (index: number, value: string) => fireEvent.input(box(index), { target: { value } });
const press = (name: string | RegExp) => fireEvent.click(card().getByRole('button', { name }));
/** Puts a macro on a key. */
async function assign(key: string, name: string) {
  const cap = screen.getByTestId(key);
  // The key after the last one may be selected by itself.
  if (cap.getAttribute('aria-pressed') !== 'true') await fireEvent.click(cap);
  await fireEvent.input(screen.getByLabelText('Search keycodes'), { target: { value: name } });
  const picker = within(screen.getByRole('group', { name: 'Keycodes' }));
  await fireEvent.click(picker.getByRole('button', { name: new RegExp(`^${name}:`) }));
}

describe('the keyboard macros in the keymap', () => {
  it('are folded, tell what they do in words, and leave out empty ones', async () => {
    await setup();
    expect(fold()).toHaveAttribute('aria-expanded', 'false');
    expect(card().getByText('2 of 16')).toBeVisible();
    expect(card().getByText(/computer macros, in the Hotkeys tab, can do more/)).toBeVisible();
    expect(lines()).toEqual([]);
    await fireEvent.click(fold());
    expect(lines()).toEqual([
      'M0 Type “Hello from my NUT65!”, press Enter No key plays it',
      'M1 Press Left Ctrl + Left Shift + Escape No key plays it',
    ]);
    expect(card().getByText('43 of 896 bytes used')).toBeVisible();
  });

  it('do not speak of other macros where there are none', async () => {
    await setup(undefined, false);
    expect(card().queryByText(/Hotkeys tab/)).not.toBeInTheDocument();
  });

  it('save themselves once one is left, and never before', async () => {
    const { device, controller } = await setup();
    await fireEvent.click(fold());
    await fireEvent.click(line(0));
    device.macroWear = 0;
    await type(0, 'Bye');
    expect(line(0)).toHaveTextContent('Type “Bye”');
    expect(card().getByText('Saves when you leave this macro.')).toBeVisible();
    await press('Insert 100 ms delay');
    expect(box(0)).toHaveValue('Bye{100}');
    expect(box(0)).toHaveFocus();
    await controller.flushPendingWrites();
    expect(device.macroWear).toBe(0);
    await leave();
    await card().findByText('Saved on the keyboard.');
    expect(played(device)).toBe('Bye\x01\x04100|');

    // What only a button has put there counts as well.
    await press('Insert key');
    await leave();
    await waitFor(() => expect(played(device)).toBe('Bye\x01\x04100|\x01\x01\x28'));
  });

  it('are undone and redone with the keys, where one can see it', async () => {
    const { device } = await setup();
    await fireEvent.click(fold());
    await fireEvent.click(line(1));
    await type(1, 'New');
    await leave();
    await waitFor(() => expect(played(device, 1)).toBe('New'));
    await fireEvent.click(fold());
    await fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    expect(line(1)).toHaveTextContent('Press Left Ctrl + Left Shift + Escape');
    await waitFor(() => expect(played(device, 1)).not.toBe('New'));
    await fireEvent.click(screen.getByRole('button', { name: 'Redo' }));
    await waitFor(() => expect(played(device, 1)).toBe('New'));
  });

  it('keep what is wrong on its line, and save the others', async () => {
    const { device } = await setup();
    await fireEvent.click(fold());
    await fireEvent.click(line(0));
    await type(0, '{KC_NOPE}');
    await fireEvent.click(line(1));
    await type(1, 'Fine');
    await leave();
    await card().findByText('Saved on the keyboard, except M0.');
    expect(played(device, 1)).toBe('Fine');
    expect(played(device)).toMatch(/^Hello from/);
    expect(line(0)).toHaveTextContent('{KC_NOPE}');
    await fireEvent.click(fold());
    expect(card().getByText('Needs a look'), 'also when it is folded').toBeVisible();
    await fireEvent.click(fold());
    expect(line(0)).toHaveAccessibleDescription(
      'Not saved: Unknown key "KC_NOPE". No key plays it',
    );
    expect(
      card().getByText(/goes on with what it had: Type “Hello from my NUT65!”, press Enter\./),
    ).toBeVisible();
  });

  it('lead from a key to its macro, and from a macro to its keys', async () => {
    const { device } = await setup();
    await assign('key-0-1', 'MC_0');
    await assign('key-0-2', 'MC_7');
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(screen.getByRole('button', { name: 'Edit macro M0' }));
    await waitFor(() => expect(box(0)).toHaveFocus());
    // It is empty, and there is a line for it now.
    await fireEvent.click(screen.getByTestId('key-0-2'));
    await fireEvent.click(screen.getByRole('button', { name: 'Write macro M7' }));
    await waitFor(() => expect(box(7)).toHaveFocus());
    await type(7, 'Seven');
    await leave();
    await waitFor(() => expect(played(device, 7)).toBe('Seven'));
    expect(lines()[2]).toMatch(/^M7 Type “Seven” Played by 2 on layer 0/);

    await fireEvent.click(screen.getByRole('button', { name: 'Layer 1' }));
    await press('Show 2 on layer 0');
    expect(screen.getByRole('button', { name: 'Layer 0' })).toHaveAttribute('aria-pressed', 'true');
    await waitFor(() => expect(screen.getByTestId('key-0-2')).toHaveFocus());
    expect(screen.getByTestId('key-0-2')).toHaveAttribute('aria-pressed', 'true');
  });

  it('can be written right after one was put on a key', async () => {
    await setup();
    await assign('key-0-1', 'MC_7');
    expect(screen.getByTestId('key-0-1')).toHaveAttribute('aria-pressed', 'true');
    await fireEvent.click(screen.getByRole('button', { name: 'Write macro M7' }));
    await waitFor(() => expect(box(7)).toHaveFocus());
    // Anything else goes on to the next key.
    await assign('key-0-1', 'KC_A');
    expect(screen.getByTestId('key-0-2')).toHaveAttribute('aria-pressed', 'true');
  });

  it('have screen readers say what is not saved, and nothing of what is', async () => {
    const { device } = await setup();
    const status = card().getByRole('status');
    await fireEvent.click(fold());
    await fireEvent.click(line(0));
    await type(0, '{KC_');
    expect(status.textContent, 'not while typing').toBe('');
    await leave();
    expect(status).toHaveTextContent('Not saved: M0.');
    await type(0, 'Fine');
    await leave();
    await waitFor(() => expect(played(device)).toBe('Fine'));
    await card().findByText('Saved on the keyboard.');
    expect(status.textContent).toBe('');
    expect(card().getAllByRole('status')).toEqual([status]);
  });

  it('say before one is changed that it has codes the app cannot read', async () => {
    const odd = [0x61, 0xe9, 0, 0xe9, 0, 0x62, 0];
    const { device, toasts } = await setup(nut65Keyboard({ macroData: odd }));
    await fireEvent.click(fold());
    await fireEvent.click(line(0));
    expect(box(0)).toHaveAccessibleDescription(
      /codes that the app cannot read. They are gone once/,
    );
    await type(0, 'b');
    expect(box(0), 'until it is saved').toHaveAccessibleDescription(/cannot read/);
    await leave();
    await waitFor(() => expect(played(device)).toBe('b'));
    await waitFor(() => expect(box(0)).not.toHaveAccessibleDescription());
    await fireEvent.click(line(2));
    expect(box(2)).not.toHaveAccessibleDescription();

    // One that has nothing else is not empty, and comes back.
    expect(line(1)).toHaveTextContent('Codes that the app cannot read');
    await fireEvent.click(line(1));
    await press('Delete M1');
    await waitFor(() => expect(played(device, 1)).toBe(''));
    toasts.items.at(-1)!.action!.run();
    await waitFor(() => expect(played(device, 1)).toBe('\xe9'));
  });

  it('keep the line of one that is emptied, so that nothing moves under a click', async () => {
    const { device } = await setup();
    await fireEvent.click(fold());
    await fireEvent.click(line(1));
    await type(1, '');
    await leave();
    await waitFor(() => expect(played(device, 1)).toBe(''));
    expect(line(1)).toHaveTextContent('Empty');
  });

  it('ask whether it was this keyboard when VIA may have cleared it', async () => {
    const storage = new MemoryStorage();
    const blank = new Array<number>(511).fill(0);
    new Journal(storage).begin(0x342de51a, [...blank, 0], [0x61, ...blank]);
    const device = nut65Keyboard({ macroData: [...blank, 0xff] });
    await setup(device, true, storage);
    expect(card().getByRole('alert')).toHaveTextContent(
      'If it was this one, it can write them again.',
    );
    expect(card().getByRole('button', { name: 'Leave it empty' })).toBeVisible();
    await press('Write them again');
    await waitFor(() => expect(played(device)).toBe('a'));
    expect(card().queryByRole('alert')).not.toBeInTheDocument();
  });

  it('begin in one that is empty and on no key', async () => {
    const { device } = await setup();
    await assign('key-0-1', 'MC_2');
    await fireEvent.click(fold());
    await press('New macro');
    await waitFor(() => expect(box(3)).toHaveFocus());
    expect(line(3)).toHaveTextContent('Empty');
    device.macroWear = 0;
    await leave();
    await card().findByText('Saved on the keyboard.');
    expect(device.macroWear).toBe(0);
  });

  it('say so when there is no room for another one', async () => {
    await setup(nut65Keyboard({ macroCount: 2, macroData: [0x61, 0, 0x62, 0] }));
    await fireEvent.click(fold());
    expect(card().getByRole('button', { name: 'New macro' })).toBeDisabled();
  });

  it('are deleted without a question, and come back', async () => {
    const { device, toasts } = await setup();
    await assign('key-0-1', 'MC_0');
    await fireEvent.click(fold());
    await fireEvent.click(line(0));
    await press('Delete M0');
    expect(lines()).toHaveLength(1);
    await waitFor(() => expect(line(1)).toHaveFocus());
    await waitFor(() => expect(played(device)).toBe(''));
    const { message, action } = toasts.items.at(-1)!;
    expect(message).toBe('Deleted the keyboard macro M0. 1 on layer 0 does nothing now.');
    action!.run();
    await waitFor(() => expect(line(0)).toHaveFocus());
    await waitFor(() => expect(played(device)).toMatch(/^Hello from/));

    await press('Delete all');
    await waitFor(() => expect(device.macroBytes.every((byte) => byte === 0)).toBe(true));
    await waitFor(() => expect(card().getByRole('button', { name: 'New macro' })).toHaveFocus());
    expect(card().getByText('None yet')).toBeVisible();
    // The first one that is on no key.
    await press('New macro');
    await type(1, 'Else');
    await leave();
    expect(toasts.items, 'the offer is over once something else is done').toHaveLength(0);
  });

  it('offer nothing back when an empty one goes', async () => {
    const { device, toasts } = await setup(nut65Keyboard());
    await fireEvent.click(fold());
    await press('New macro');
    await press('Delete M0');
    expect(lines()).toEqual([]);
    expect(toasts.items).toEqual([]);
    expect(device.macroWear).toBe(0);
  });

  it('ask the user to look when they are half written', async () => {
    const half = [0x61, 0, 0x62, 0, ...new Array<number>(507).fill(0), 0xff];
    const { device } = await setup(nut65Keyboard({ macroData: half }));
    expect(card().getByRole('alert')).toHaveTextContent('the keyboard plays none');
    expect(lines()).toHaveLength(2);
    await press('They are right');
    await waitFor(() => expect(played(device, 1)).toBe('b'));
    expect(card().queryByRole('alert')).not.toBeInTheDocument();
  });

  it('say why the keyboard did not take them, and try again', async () => {
    const { device } = await setup(nut65Keyboard());
    const send = device.sendReport.bind(device);
    const refuse = vi
      .spyOn(device, 'sendReport')
      .mockImplementation((report) =>
        report[0] === 0x0f ? Promise.reject(new Error('It is busy.')) : send(report),
      );
    await fireEvent.click(fold());
    await press('New macro');
    await type(0, 'Hi');
    await leave();
    await card().findByText(/^Could not save: It is busy\./);
    refuse.mockRestore();
    await press('Try again');
    await card().findByText('Saved on the keyboard.');
    expect(played(device)).toBe('Hi');
  });
});
