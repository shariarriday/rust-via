import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { createDemoKeyboard } from '$lib/device/demo';
import { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { COMPUTER_KEYS } from '$lib/profiles/computer-keys';
import type { Binding } from '$lib/profiles/model';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { connectedDemo } from '../../test/controller';
import { FakeNative } from '../../test/fake-native';
import KeymapTab from './KeymapTab.svelte';

const F13 = 0x68;

const hotkey = (trigger: string, change: Partial<Binding> = {}): Binding => ({
  trigger,
  action: 'open',
  value: 'calc',
  when: 'press',
  enabled: true,
  ...change,
});

async function setup(bindings: Binding[] = [], keyboard = createDemoKeyboard()) {
  const { controller, device, plugins, toasts, notify } = await connectedDemo(keyboard, {
    demo: false,
  });
  await plugins.load();
  const native = new FakeNative();
  native.profiles.profiles[0]!.bindings = bindings;
  const profiles = new ProfilesStore(native);
  await profiles.load();
  const { unmount } = render(KeymapTab, {
    props: { controller, profiles, plugins, toasts, native },
  });
  const saved = () => native.profiles.profiles[0]!.bindings;
  return { controller, device, native, profiles, toasts, notify, saved, unmount };
}

const card = () => within(screen.getByRole('region', { name: 'On the computer' }));
const begin = () => card().getByRole('button', { name: 'Do something on the computer' });
const press = (name: string) => fireEvent.click(card().getByRole('button', { name }));
const type = (value: string) =>
  fireEvent.input(card().getByLabelText('Action value'), { target: { value } });

describe('ComputerKeyCard', () => {
  it('gives a key on any layer an action on the computer', async () => {
    const { device, saved, toasts } = await setup([hotkey('F13'), hotkey('Ctrl+F14')]);
    expect(begin()).toBeDisabled();
    await fireEvent.click(screen.getByRole('button', { name: 'Layer 1' }));
    await fireEvent.click(screen.getByTestId('key-1-6'));
    await fireEvent.click(begin());
    expect(card().getByText(/does nothing while the app is not running/)).toBeInTheDocument();
    await type('firefox');
    await press('Put it on this key');
    await waitFor(() => expect(toasts.items.at(-1)?.message).toMatch(/^Saved/));
    // F13 and F14 were taken.
    expect(saved().at(-1)).toEqual(hotkey('F15', { value: 'firefox' }));
    expect(device.keymap[1]?.[1]?.[6]).toBe(F13 + 2);
    expect(screen.getByTestId('key-1-6')).toHaveTextContent('Open firefox');
    expect(screen.getByTestId('key-1-6').getAttribute('aria-label')).toBe(
      'Open firefox (F15, on the computer)',
    );
  });

  it('says where it rests', async () => {
    const { profiles } = await setup();
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(begin());
    expect(card().queryByText(/It also does nothing in/)).not.toBeInTheDocument();
    profiles.addProfile('game.exe');
    profiles.current!.onlyOwnHotkeys = true;
    expect(
      await card().findByText(/It also does nothing in game, where only its own hotkeys work/),
    ).toBeInTheDocument();
  });

  it('offers everything a hotkey can do', async () => {
    const { saved } = await setup();
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(begin());
    const action = card().getByLabelText('Action');
    await fireEvent.change(action, { target: { value: 'toggle' } });
    const value = card().getByLabelText('Action value');
    expect(within(value).getByRole('option', { name: 'Music light' })).toBeInTheDocument();
    await fireEvent.change(action, { target: { value: 'output' } });
    await fireEvent.change(card().getByLabelText('Action value'), { target: { value: 'Headset' } });
    await press('Put it on this key');
    await waitFor(() => {
      expect(screen.getByTestId('key-0-1')).toHaveTextContent('Sound to Headset');
    });
    expect(saved()).toEqual([hotkey('F13', { action: 'output', value: 'Headset' })]);
  });

  it('changes what such a key does, and leaves the key alone', async () => {
    const { device, saved, controller } = await setup([hotkey('F13')]);
    await controller.setKeycode(0, 0, 1, F13);
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await press('Change what it does');
    expect(card().getByLabelText('Action value')).toHaveValue('calc');
    await type('notepad');
    const writes = device.receivedReports.length;
    await press('Save');
    await waitFor(() => expect(saved()).toEqual([hotkey('F13', { value: 'notepad' })]));
    expect(device.receivedReports).toHaveLength(writes);
  });

  it('changes nothing on the keyboard when the hotkey is refused', async () => {
    const { device, native, saved } = await setup();
    const before = device.keymap;
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(begin());
    native.rejectSave = 'choose the program to open';
    await press('Put it on this key');
    expect(await screen.findByRole('alert')).toHaveTextContent('choose the program to open');
    expect(device.keymap).toEqual(before);
    expect(saved()).toEqual([]);
    // Another key starts afresh.
    await fireEvent.click(screen.getByTestId('key-0-2'));
    expect(begin()).toBeEnabled();
  });

  it('takes the hotkey back when the keyboard refuses the key', async () => {
    const keyboard = createDemoKeyboard();
    const { notify, saved } = await setup([], keyboard);
    const send = SimulatedKeyboard.prototype.sendReport;
    keyboard.sendReport = async (data) => {
      if (data[0] === 0x05) throw new Error('gone');
      return send.call(keyboard, data);
    };
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(begin());
    await type('firefox');
    await press('Put it on this key');
    await waitFor(() => expect(notify).toHaveBeenCalledWith('error', expect.anything()));
    await waitFor(() => expect(saved()).toEqual([]));
  });

  it('writes the key that was selected, whatever is selected by the time it is saved', async () => {
    const { device, native, saved } = await setup();
    const before = structuredClone(device.keymap);
    let finish = () => {};
    const save = native.saveProfiles.bind(native);
    native.saveProfiles = async (config) => {
      await new Promise<void>((resolve) => (finish = resolve));
      return save(config);
    };
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(begin());
    await type('firefox');
    await press('Put it on this key');
    await fireEvent.click(screen.getByRole('button', { name: 'Layer 2' }));
    await fireEvent.click(screen.getByTestId('key-1-6'));
    finish();
    await waitFor(() => expect(device.keymap[0]?.[0]?.[1]).toBe(F13));
    before[0]![0]![1] = F13;
    expect(device.keymap).toEqual(before);
    expect(saved()).toHaveLength(1);
  });

  it('takes the hotkey back when the keyboard is gone', async () => {
    const { controller, native, saved, unmount } = await setup();
    const save = native.saveProfiles.bind(native);
    native.saveProfiles = async (config) => {
      native.saveProfiles = save;
      const inactive = await save(config);
      // The app shows its other page then.
      unmount();
      await controller.disconnect();
      return inactive;
    };
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(begin());
    await type('firefox');
    await press('Put it on this key');
    await waitFor(() => expect(native.saveProfiles).toBe(save));
    await waitFor(() => expect(saved()).toEqual([]));
  });

  it('leaves the keys that macros press alone, and the focus where it belongs', async () => {
    const { controller } = await setup();
    await controller.saveMacros([[{ type: 'tap', keycode: F13 }]]);
    await fireEvent.click(screen.getByTestId('key-0-1'));
    await fireEvent.click(begin());
    expect(card().getByText(/The key sends F14/)).toBeInTheDocument();
    await waitFor(() => expect(card().getByLabelText('Action')).toHaveFocus());
    await press('Cancel');
    await waitFor(() => expect(begin()).toHaveFocus());
  });

  it('says when all twelve keys are taken', async () => {
    await setup(COMPUTER_KEYS.map((name) => hotkey(name)));
    expect(screen.queryByText(/All twelve keys/)).not.toBeInTheDocument();
    await fireEvent.click(screen.getByTestId('key-0-1'));
    expect(begin()).toBeDisabled();
    expect(card().getByText(/All twelve keys/)).toBeInTheDocument();
  });

  it('leaves keys with several hotkeys to the Hotkeys tab', async () => {
    const mute = hotkey('F13', { action: 'volume', value: 'mute', when: 'hold' });
    const { controller } = await setup([hotkey('F13', { when: 'tap' }), mute]);
    await controller.setKeycode(0, 0, 1, F13);
    await fireEvent.click(screen.getByTestId('key-0-1'));
    expect(card().getByText(/Open calc, Hold: Mute/)).toBeInTheDocument();
    expect(card().queryByRole('button')).not.toBeInTheDocument();
  });

  it('does not draw a hotkey on a key that is not finished', async () => {
    const begun = hotkey('F14', { value: '' });
    const { controller } = await setup([hotkey('F13', { value: 'calc' }), begun]);
    await controller.setKeycode(0, 0, 1, F13);
    await controller.setKeycode(0, 0, 2, F13 + 1);
    await waitFor(() => expect(screen.getByTestId('key-0-1')).toHaveTextContent('Open calc'));
    expect(screen.getByTestId('key-0-2')).toHaveTextContent('F14');
  });

  it('is only in the desktop app, and for real keys', async () => {
    const { controller, plugins, toasts } = await connectedDemo(undefined, { demo: false });
    const { unmount } = render(KeymapTab, { props: { controller, plugins, toasts } });
    expect(screen.queryByRole('region', { name: 'On the computer' })).not.toBeInTheDocument();
    unmount();
    const demo = await connectedDemo();
    const profiles = new ProfilesStore(new FakeNative());
    await profiles.load();
    render(KeymapTab, { props: { ...demo, profiles } });
    expect(screen.queryByRole('region', { name: 'On the computer' })).not.toBeInTheDocument();
  });
});
