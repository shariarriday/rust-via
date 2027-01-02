import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import { FakeNative, newProfile } from '../../test/fake-native';
import { leave } from '../../test/leave';
import { unfoldAll } from '../../test/unfold';
import HotkeysTab from './HotkeysTab.svelte';

async function setup(prepare: (native: FakeNative) => void = () => {}, unfold = unfoldAll) {
  const native = new FakeNative();
  native.profiles.profiles = [
    newProfile('Default', {
      bindings: [{ trigger: 'F1', action: 'run', value: 'calc', when: 'press', enabled: true }],
    }),
    newProfile('Code', {
      apps: ['code'],
      bindings: [
        { trigger: 'F1', action: 'play', value: 'Greeting', when: 'press', enabled: true },
      ],
    }),
  ];
  native.profiles.macros = [{ name: 'Greeting', text: 'Hello' }];
  prepare(native);
  const toasts = new ToastStore();
  const store = new ProfilesStore(native);
  const plugins = new PluginsStore(native);
  await Promise.all([store.load(), plugins.load()]);
  render(HotkeysTab, { props: { store, plugins, toasts, onprofile: () => {} } });
  await unfold();
  return { native, toasts };
}

const hotkeys = () => within(screen.getByRole('region', { name: 'Hotkeys' }));
const macros = () => within(screen.getByRole('region', { name: 'Computer macros' }));
const automations = () => within(screen.getByRole('region', { name: 'Automations' }));

describe('HotkeysTab', () => {
  it('lists the hotkeys of every profile and finds them', async () => {
    const warn = vi.spyOn(console, 'warn');
    await setup();
    expect(hotkeys().getAllByLabelText('Key or shortcut')).toHaveLength(2);
    expect(hotkeys().getByText('Replaces the one in Default')).toBeInTheDocument();
    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'calc' } });
    expect(hotkeys().getAllByLabelText('Key or shortcut')).toHaveLength(1);
    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'zzz' } });
    expect(hotkeys().getByText('Nothing matches.')).toBeInTheDocument();
    expect(warn).not.toHaveBeenCalled();
  });

  it('finds a hotkey by its keys, or says that they are free', async () => {
    const { native } = await setup();
    const button = () => hotkeys().getByRole('button', { name: /^Press/ });
    const press = async (...keys: { code: string; key: string; ctrlKey?: boolean }[]) => {
      await fireEvent.click(button());
      expect(button()).toHaveTextContent('Press keys…');
      for (const key of keys) await fireEvent.keyDown(button(), key);
      for (const key of keys) await fireEvent.keyUp(button(), key);
      expect(button()).toHaveTextContent('Press its keys');
    };
    await press({ code: 'F1', key: 'F1' });
    expect(hotkeys().getByRole('status')).toHaveTextContent('F1 does something in Default, Code.');
    expect(hotkeys().getAllByLabelText('Key or shortcut')).toHaveLength(2);
    await press({ code: 'CapsLock', key: 'CapsLock' }, { code: 'KeyT', key: 't' });
    expect(hotkeys().getByRole('status')).toHaveTextContent('CAPS+T is free.');
    expect(hotkeys().getByText('Nothing matches.')).toBeInTheDocument();
    // Esc cancels, and what was found stays.
    await press({ code: 'Escape', key: 'Escape' });
    expect(hotkeys().getByRole('status')).toHaveTextContent('CAPS+T is free.');

    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'calc' } });
    expect(hotkeys().queryByRole('status')).not.toBeInTheDocument();
    expect(hotkeys().getAllByLabelText('Key or shortcut')).toHaveLength(1);
    await press({ code: 'KeyC', key: 'c', ctrlKey: true });
    expect(screen.getByLabelText('Find a hotkey')).toHaveValue('');
    await fireEvent.click(hotkeys().getByRole('button', { name: 'Show all hotkeys' }));
    expect(hotkeys().getAllByLabelText('Key or shortcut')).toHaveLength(2);
    expect(native.profiles.profiles[0]?.bindings[0]?.trigger).toBe('F1');
  });

  it('lists what is worth a look, and leads to each', async () => {
    await setup((native) => {
      native.profiles.profiles[1]!.bindings[0]!.enabled = false;
    });
    const list = hotkeys().getByRole('list', { name: 'Worth a look' });
    expect(within(list).getAllByRole('button')).toHaveLength(1);
    await fireEvent.input(screen.getByLabelText('Find a hotkey'), { target: { value: 'calc' } });
    await fireEvent.click(within(list).getByText('F1 in Code is turned off.'));
    const triggers = hotkeys().getAllByLabelText('Key or shortcut');
    expect(triggers).toHaveLength(2);
    await waitFor(() => expect(triggers[1]).toHaveFocus());

    await fireEvent.click(screen.getByLabelText('Use hotkey F1', { selector: ':not(:checked)' }));
    await fireEvent.input(triggers[1]!, { target: { value: 'F2' } });
    expect(hotkeys().queryByText(/Worth a look/)).not.toBeInTheDocument();
  });

  it('says where hotkeys and text shortcuts rest', async () => {
    await setup((native) => {
      native.profiles.profiles[1]!.onlyOwnHotkeys = true;
    });
    const where = /rest in Code, where only its own hotkeys work/;
    expect(hotkeys().getByText(where)).toBeInTheDocument();
    const shortcuts = within(screen.getByRole('region', { name: 'Text shortcuts' }));
    expect(shortcuts.getByText(where)).toBeInTheDocument();
    expect(hotkeys().queryByText('Replaces the one in Default')).not.toBeInTheDocument();
    await fireEvent.click(hotkeys().getByRole('button', { name: 'Press its keys' }));
    const button = hotkeys().getByRole('button', { name: 'Press keys…' });
    await fireEvent.keyDown(button, { code: 'F1', key: 'F1' });
    await fireEvent.keyUp(button, { code: 'F1', key: 'F1' });
    expect(hotkeys().getByText('F1 does something in Default, Code.')).toBeInTheDocument();
  });

  it('has a key do nothing, and is honest about the Windows key', async () => {
    const { native } = await setup();
    const trigger = hotkeys().getAllByLabelText('Key or shortcut')[0]!;
    await fireEvent.change(hotkeys().getAllByLabelText('Action')[0]!, {
      target: { value: 'nothing' },
    });
    expect(hotkeys().getByText('No app gets the key.')).toBeInTheDocument();
    expect(hotkeys().queryByText(/^Shortcuts with it/)).not.toBeInTheDocument();
    await fireEvent.input(trigger, { target: { value: 'LGUI' } });
    expect(hotkeys().getByText(/^Shortcuts with it do not work then/)).toBeInTheDocument();
    expect(hotkeys().queryByText(/Worth a look/)).not.toBeInTheDocument();
    await leave();
    await waitFor(() =>
      expect(native.profiles.profiles[0]?.bindings).toEqual([
        { trigger: 'LGUI', action: 'nothing', value: '', when: 'press', enabled: true },
      ]),
    );
  });

  it('records a shortcut, unless Esc cancels', async () => {
    const { native } = await setup();
    const trigger = hotkeys().getAllByLabelText('Key or shortcut')[0]!;
    const record = () =>
      fireEvent.click(screen.getAllByRole('button', { name: /^Record key/ })[0]!);
    await record();
    expect(trigger).toHaveAttribute('placeholder', 'Press keys…');
    await fireEvent.keyDown(trigger, { key: 'Escape', code: 'Escape' });
    expect(trigger).toHaveValue('F1');
    expect(trigger).not.toHaveAttribute('placeholder', 'Press keys…');
    await record();
    await fireEvent.keyDown(trigger, { code: 'ShiftLeft', shiftKey: true });
    await fireEvent.keyDown(trigger, { code: 'KeyM', ctrlKey: true, shiftKey: true });
    await fireEvent.keyUp(trigger, { code: 'KeyM', ctrlKey: true, shiftKey: true });
    await fireEvent.keyDown(trigger, { code: 'KeyX' });
    expect(trigger).toHaveValue('Ctrl+Shift+M');
    expect(native.profiles.profiles[0]?.bindings[0]?.trigger).toBe('F1');
    await leave();
    await waitFor(() =>
      expect(native.profiles.profiles[0]?.bindings[0]?.trigger).toBe('Ctrl+Shift+M'),
    );
  });

  it('records a key that is held for another one', async () => {
    const { native } = await setup();
    const trigger = hotkeys().getAllByLabelText('Key or shortcut')[0]!;
    const record = () =>
      fireEvent.click(screen.getAllByRole('button', { name: /^Record key/ })[0]!);
    const caps = { code: 'CapsLock', key: 'CapsLock' };
    await record();
    await fireEvent.keyDown(trigger, caps);
    await fireEvent.keyDown(trigger, { ...caps, repeat: true });
    expect(trigger).toHaveValue('CAPS');
    await fireEvent.keyDown(trigger, { code: 'ControlLeft', key: 'Control', ctrlKey: true });
    await fireEvent.keyDown(trigger, { code: 'Escape', key: 'Escape', ctrlKey: true });
    expect(trigger).toHaveValue('Ctrl+CAPS+ESC');

    // Let go before the next one, they do not belong together.
    await record();
    await fireEvent.keyDown(trigger, caps);
    await fireEvent.keyUp(trigger, caps);
    await fireEvent.keyDown(trigger, { code: 'KeyT', key: 't' });
    expect(trigger).toHaveValue('CAPS');

    await record();
    await fireEvent.keyDown(trigger, caps);
    await fireEvent.keyDown(trigger, { code: 'KeyT', key: 't' });
    await leave();
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings[0]?.trigger).toBe('CAPS+T'));
  });

  it('adds a hotkey that turns the lights off, and switches another one off', async () => {
    const warn = vi.spyOn(console, 'warn');
    const { native } = await setup();
    await fireEvent.click(hotkeys().getAllByRole('checkbox')[0]!);
    await fireEvent.change(screen.getByLabelText('Profile of the new hotkey'), {
      target: { value: '0' },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    const trigger = hotkeys().getAllByLabelText('Key or shortcut')[1]!;
    await fireEvent.click(screen.getByRole('button', { name: 'Record key without keys' }));
    await fireEvent.keyDown(trigger, { code: 'F12', key: 'F12', ctrlKey: true });
    expect(trigger).toHaveValue('Ctrl+F12');
    await fireEvent.change(hotkeys().getAllByLabelText('Action')[1]!, {
      target: { value: 'toggle' },
    });
    const value = hotkeys().getAllByLabelText('Action value')[1]!;
    expect(value).toHaveValue('rgb');
    expect(within(value).getByRole('option', { name: 'Music light' })).toBeInTheDocument();
    await leave();
    await waitFor(() =>
      expect(native.profiles.profiles[0]?.bindings).toEqual([
        { trigger: 'F1', action: 'run', value: 'calc', when: 'press', enabled: false },
        { trigger: 'Ctrl+F12', action: 'toggle', value: 'rgb', when: 'press', enabled: true },
      ]),
    );
    expect(warn).not.toHaveBeenCalled();
  });

  it('turns text shortcuts into longer text', async () => {
    const { native, toasts } = await setup();
    const card = within(screen.getByRole('region', { name: 'Text shortcuts' }));
    expect(card.getByText('No text shortcuts yet.')).toBeInTheDocument();
    for (const [typed, text] of [
      [';mail', 'me@example.com'],
      [';now', '{date} {time}'],
    ]) {
      await fireEvent.click(card.getByRole('button', { name: 'New text shortcut' }));
      await fireEvent.input(card.getAllByLabelText('What you type').at(-1)!, {
        target: { value: typed },
      });
      await fireEvent.input(card.getAllByLabelText('What takes its place').at(-1)!, {
        target: { value: text },
      });
    }
    await fireEvent.click(card.getByLabelText('Use ;now'));
    await waitFor(() =>
      expect(native.profiles.snippets).toEqual([
        { typed: ';mail', text: 'me@example.com', enabled: true },
        { typed: ';now', text: '{date} {time}', enabled: false },
      ]),
    );
    await fireEvent.click(card.getByRole('button', { name: 'Remove ;mail' }));
    expect(card.getAllByLabelText('What you type')).toHaveLength(1);
    expect(toasts.items.at(-1)?.message).toBe('Deleted the text shortcut ;mail.');
  });

  it('lists the devices sound can play through', async () => {
    await setup();
    await fireEvent.change(hotkeys().getAllByLabelText('Action')[0]!, {
      target: { value: 'output' },
    });
    const value = hotkeys().getAllByLabelText('Action value')[0]!;
    expect(value).toHaveValue('next');
    expect(await within(value).findByRole('option', { name: 'Headset' })).toBeInTheDocument();
  });

  it('has a key for each keyboard layout, and says when one is gone', async () => {
    const { native } = await setup((native) => {
      native.profiles.profiles[0]!.bindings[0] = {
        ...{ trigger: 'F1', action: 'language', value: 'German' },
        ...{ when: 'press', enabled: true },
      };
    });
    const value = hotkeys().getAllByLabelText('Action value')[0]!;
    expect(await within(value).findByRole('option', { name: 'Russian' })).toBeInTheDocument();
    expect(value).toHaveDisplayValue('German (missing)');
    await fireEvent.change(value, { target: { value: 'Russian' } });
    expect(within(value).queryByRole('option', { name: /missing/ })).not.toBeInTheDocument();

    // By itself, it has to be a certain one.
    await fireEvent.click(automations().getByRole('button', { name: 'New automation' }));
    await fireEvent.change(automations().getByLabelText('Action'), {
      target: { value: 'language' },
    });
    const offered = within(automations().getByLabelText('Action value')).getAllByRole('option');
    expect(offered.map(({ textContent }) => textContent)).toEqual(['English (US)', 'Russian']);
    await leave();
    await waitFor(() => expect(native.profiles.rules).toHaveLength(1));
    expect(native.profiles.rules[0]).toMatchObject({ action: 'language', value: 'English (US)' });
    expect(native.profiles.profiles[0]?.bindings[0]?.value).toBe('Russian');
  });

  it('says what is remembered to type a word again', async () => {
    await setup();
    const hint = /keys of the last word are remembered, in memory only/;
    expect(hotkeys().queryByText(hint)).not.toBeInTheDocument();
    await fireEvent.change(hotkeys().getAllByLabelText('Action')[0]!, {
      target: { value: 'text' },
    });
    await fireEvent.change(hotkeys().getAllByLabelText('Action value')[0]!, {
      target: { value: 'retype' },
    });
    expect(hotkeys().getByText(hint)).toBeInTheDocument();
  });

  it('gives one key a tap and a hold, and says when they cannot be told apart', async () => {
    const { native } = await setup();
    const how = () => hotkeys().getAllByLabelText('How it is pressed');
    await fireEvent.change(how()[0]!, { target: { value: 'tap' } });
    await fireEvent.change(screen.getByLabelText('Profile of the new hotkey'), {
      target: { value: '0' },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    await fireEvent.input(hotkeys().getAllByLabelText('Key or shortcut')[1]!, {
      target: { value: 'F1' },
    });
    await fireEvent.input(hotkeys().getAllByLabelText('Action value')[1]!, {
      target: { value: 'Word' },
    });
    const clash = /^Not active: "F1" cannot act at once/;
    expect(await hotkeys().findByText(clash)).toBeInTheDocument();
    await fireEvent.change(how()[1]!, { target: { value: 'hold' } });
    await waitFor(() => expect(hotkeys().queryByText(clash)).not.toBeInTheDocument());

    const action = hotkeys().getAllByLabelText('Action')[1]!;
    await fireEvent.change(action, { target: { value: 'overlay' } });
    expect(hotkeys().getByText(/as long as the key is held/)).toBeInTheDocument();
    await fireEvent.change(action, { target: { value: 'volume' } });
    const kind = hotkeys().getAllByLabelText('Action value')[1]!;
    expect(kind).toHaveValue('+');
    await fireEvent.change(kind, { target: { value: 'mute' } });
    expect(hotkeys().queryByLabelText('Volume in percent')).not.toBeInTheDocument();
    await fireEvent.change(kind, { target: { value: '-' } });
    await fireEvent.input(hotkeys().getByLabelText('Volume in percent'), {
      target: { value: '10' },
    });
    await fireEvent.input(screen.getByLabelText(/Held after/), { target: { value: '150' } });
    await leave();
    await waitFor(() => expect(native.profiles.tapTime).toBe(150));
    expect(native.profiles.profiles[0]?.bindings).toEqual([
      { trigger: 'F1', action: 'run', value: 'calc', when: 'tap', enabled: true },
      { trigger: 'F1', action: 'volume', value: '-10', when: 'hold', enabled: true },
    ]);
  });

  it('has keys keep a window on top and make the screen brighter or darker', async () => {
    const { native } = await setup();
    const [first, second] = hotkeys().getAllByLabelText('Action');
    await fireEvent.change(first!, { target: { value: 'volume' } });
    const value = () => hotkeys().getAllByLabelText('Action value')[0]!;
    expect(value()).toHaveAttribute('title', 'It goes on while the key is held.');
    await fireEvent.change(value(), { target: { value: 'mute' } });
    expect(value()).not.toHaveAttribute('title');
    await fireEvent.change(first!, { target: { value: 'window' } });
    await fireEvent.change(value(), { target: { value: 'on-top' } });

    await fireEvent.change(second!, { target: { value: 'brightness' } });
    expect(hotkeys().getByText(/the one with the window in front/)).toBeInTheDocument();
    const percent = hotkeys().getByLabelText('Brightness in percent');
    expect(percent).toHaveValue(10);
    await fireEvent.change(hotkeys().getAllByLabelText('Action value')[1]!, {
      target: { value: '-' },
    });
    await fireEvent.input(percent, { target: { value: '20' } });
    await leave();
    await waitFor(() =>
      expect(
        native.profiles.profiles.map(({ bindings }) => [bindings[0]?.action, bindings[0]?.value]),
      ).toEqual([
        ['window', 'on-top'],
        ['brightness', '-20'],
      ]),
    );
  });

  it('has a key hold the microphone, and another one change the volume of the app', async () => {
    const { native } = await setup();
    const [first, second] = hotkeys().getAllByLabelText('Action');
    await fireEvent.change(first!, { target: { value: 'talk' } });
    const talk = hotkeys().getAllByLabelText('Action value')[0]!;
    expect(talk).toHaveValue('push');
    expect(hotkeys().getByText(/You are heard until you press this key/)).toBeInTheDocument();
    await fireEvent.change(talk, { target: { value: 'mute' } });
    expect(hotkeys().queryByText(/You are heard until/)).not.toBeInTheDocument();

    await fireEvent.change(second!, { target: { value: 'volume' } });
    const whose = hotkeys().getByLabelText('Whose volume');
    expect(whose).toHaveValue('all');
    await fireEvent.change(whose, { target: { value: 'app' } });
    await fireEvent.input(hotkeys().getByLabelText('Volume in percent'), {
      target: { value: '10' },
    });
    const kind = hotkeys().getAllByLabelText('Action value')[1]!;
    await leave();
    const saved = () =>
      native.profiles.profiles.map(({ bindings }) => [bindings[0]?.action, bindings[0]?.value]);
    await waitFor(() =>
      expect(saved()).toEqual([
        ['talk', 'mute'],
        ['volume', 'app +10'],
      ]),
    );
    await fireEvent.change(kind, { target: { value: 'mute' } });
    expect(whose).toHaveValue('app');
    await leave();
    await waitFor(() => expect(saved()[1]).toEqual(['volume', 'app mute']));
    await fireEvent.change(whose, { target: { value: 'all' } });
    await leave();
    await waitFor(() => expect(saved()[1]).toEqual(['volume', 'mute']));
  });

  it('records a macro and renames it everywhere', async () => {
    const { native } = await setup();
    await fireEvent.input(macros().getByLabelText('Macro name'), { target: { value: 'Hi' } });
    expect(hotkeys().getAllByLabelText('Action value')[1]).toHaveValue('Hi');
    await fireEvent.click(macros().getByRole('button', { name: 'Record Hi' }));
    const box = macros().getByLabelText('Recording Hi');
    await fireEvent.keyDown(box, { key: '!', code: 'Digit1', shiftKey: true });
    await fireEvent.keyDown(box, { key: 'Enter', code: 'Enter' });
    await fireEvent.keyDown(box, { key: 'Enter', code: 'Enter', repeat: true });
    await fireEvent.click(macros().getByRole('button', { name: 'Record Hi' }));
    expect(macros().getByLabelText('What Hi types')).toHaveValue('Hello!{KC_ENT}');
    await leave();
    await waitFor(() =>
      expect(native.profiles.macros).toEqual([{ name: 'Hi', text: 'Hello!{KC_ENT}' }]),
    );
    expect(native.profiles.profiles[1]?.bindings[0]?.value).toBe('Hi');
  });

  it('deletes a macro, says what played it, and can have it back', async () => {
    const { native, toasts } = await setup();
    await fireEvent.click(macros().getByRole('button', { name: 'New macro' }));
    await fireEvent.click(macros().getByRole('button', { name: 'Delete Macro 1' }));
    expect(toasts.items.at(-1)?.message).toBe('Deleted the macro “Macro 1”.');
    await fireEvent.click(macros().getByRole('button', { name: 'Delete Greeting' }));
    // The offer for the one before would undo this one.
    expect(toasts.items.map(({ message }) => message)).toEqual([
      'Deleted the macro “Greeting”. 1 hotkey that played it does nothing now.',
    ]);
    expect(await macros().findByText(/No computer macros yet/)).toBeInTheDocument();
    expect(hotkeys().getByText('Greeting (missing)')).toBeInTheDocument();
    await waitFor(() => expect(native.profiles.macros).toEqual([]));
    toasts.items[0]!.action!.run();
    await waitFor(() =>
      expect(native.profiles.macros).toEqual([{ name: 'Greeting', text: 'Hello' }]),
    );
    expect(toasts.items).toEqual([]);
    expect(hotkeys().queryByText('Greeting (missing)')).not.toBeInTheDocument();
  });

  it('says which way a hotkey turns something', async () => {
    const { native } = await setup();
    await fireEvent.change(hotkeys().getAllByLabelText('Action')[0]!, {
      target: { value: 'toggle' },
    });
    const way = hotkeys().getByLabelText('Which way');
    expect(way).toHaveValue('');
    await fireEvent.change(way, { target: { value: ' off' } });
    const value = hotkeys().getAllByLabelText('Action value')[0]!;
    await fireEvent.change(value, { target: { value: 'microphone' } });
    await leave();
    await waitFor(() =>
      expect(native.profiles.profiles[0]?.bindings[0]?.value).toBe('microphone off'),
    );
  });

  it('makes an automation for a time and one for an app', async () => {
    const warn = vi.spyOn(console, 'warn');
    const { native, toasts } = await setup();
    expect(automations().getByText('No automations yet.')).toBeInTheDocument();
    const add = automations().getByRole('button', { name: 'New automation' });
    await fireEvent.click(add);
    await fireEvent.click(add);
    const [first, second] = automations()
      .getAllByRole('group', { name: /^Automation \d/ })
      .map((group) => within(group));

    await fireEvent.input(first!.getByLabelText('Time'), { target: { value: '08:30' } });
    for (const day of ['Sat', 'Sun']) {
      await fireEvent.click(first!.getByRole('button', { name: day }));
    }
    expect(first!.getByRole('button', { name: 'Mon' })).toHaveAttribute('aria-pressed', 'true');
    await fireEvent.input(first!.getByLabelText('Action value'), { target: { value: 'outlook' } });

    await fireEvent.change(second!.getByLabelText('When'), { target: { value: 'appFront' } });
    expect(second!.queryByLabelText('Time')).not.toBeInTheDocument();
    await fireEvent.input(second!.getByLabelText('App'), { target: { value: 'zoom' } });
    // Nothing that follows a key, and no "Switch" that could go the wrong way.
    const action = second!.getByLabelText('Action');
    expect(within(action).queryByRole('option', { name: 'Act as key' })).not.toBeInTheDocument();
    await fireEvent.change(action, { target: { value: 'volume' } });
    const kinds = within(second!.getByLabelText('Action value')).getAllByRole('option');
    expect(kinds.map(({ textContent }) => textContent)).not.toContain('Mute, or not');
    await fireEvent.change(action, { target: { value: 'window' } });
    const places = within(second!.getByLabelText('Action value'));
    const offered = places.getAllByRole('option').map(({ textContent }) => textContent);
    expect(offered).not.toContain('Maximise, or back');
    const thirds = within(places.getByRole('group', { name: 'Thirds' }));
    expect(thirds.getByRole('option', { name: 'Middle third' })).toBeInTheDocument();
    await fireEvent.change(action, { target: { value: 'toggle' } });
    const ways = within(second!.getByLabelText('Which way')).getAllByRole('option');
    expect(ways.map(({ textContent }) => textContent)).toEqual(['On', 'Off']);
    await fireEvent.click(automations().getByLabelText('Use automation 2'));
    await waitFor(() => expect(native.profiles.rules[1]?.enabled).toBe(false));
    expect(native.profiles.rules).toEqual([
      {
        trigger: { on: 'time', at: '08:30', days: ['mon', 'tue', 'wed', 'thu', 'fri'] },
        action: 'open',
        value: 'outlook',
        enabled: true,
      },
      {
        trigger: { on: 'appFront', app: 'zoom' },
        action: 'toggle',
        value: 'rgb on',
        enabled: false,
      },
    ]);
    await fireEvent.click(automations().getByRole('button', { name: 'Remove automation 1' }));
    expect(automations().getByLabelText('App')).toHaveValue('zoom');
    expect(toasts.items.at(-1)?.message).toMatch(/^Deleted the automation “.*08:30.*”\.$/);
    expect(warn).not.toHaveBeenCalled();
  });

  it('opens an app by its name, and says what pressing the key again does', async () => {
    const { native } = await setup();
    const choose = async (all: ReturnType<typeof hotkeys>) => {
      await fireEvent.change(all.getAllByLabelText('Action')[0]!, { target: { value: 'open' } });
      const field = all.getAllByLabelText('Action value')[0]!;
      await fireEvent.focus(field);
      await waitFor(() => expect(native.appsRead).toBe(1));
      const again = all.queryByText(/^Pressed again/) !== null;
      // Nobody knows which windows are its own.
      await fireEvent.input(field, { target: { value: 'Control Panel' } });
      expect(field).not.toHaveAttribute('title');
      await fireEvent.input(field, { target: { value: 'winword' } });
      expect(field.hasAttribute('title')).toBe(again);
      await fireEvent.mouseDown(
        within(await all.findByRole('listbox', { name: 'Apps' })).getByRole('option'),
      );
      return again;
    };
    expect(await choose(hotkeys())).toBe(true);
    await fireEvent.click(automations().getByRole('button', { name: 'New automation' }));
    expect(await choose(automations())).toBe(false);
    await leave();
    await waitFor(() => expect(native.profiles.rules[0]).toMatchObject({ value: 'Word' }));
    expect(native.profiles.profiles[0]?.bindings[0]).toMatchObject({ value: 'Word' });
    expect(native.appsRead).toBe(1);
  });

  it('promises nothing about pressing a key again where the desktop does not let it', async () => {
    const { native } = await setup();
    native.apps = native.apps.map((app) => ({ ...app, switches: false }));
    const all = hotkeys();
    await fireEvent.change(all.getAllByLabelText('Action')[0]!, { target: { value: 'open' } });
    const field = all.getAllByLabelText('Action value')[0]!;
    await fireEvent.focus(field);
    await fireEvent.click(field);
    expect(await all.findByRole('listbox', { name: 'Apps' })).toBeInTheDocument();
    expect(all.queryByText(/^Pressed again/)).not.toBeInTheDocument();
  });

  it('adds actions to a macro, where the cursor is', async () => {
    const { native } = await setup();
    const text = () => macros().getByLabelText<HTMLTextAreaElement>('What Greeting types');
    const add = async (action: string, value: string) => {
      await fireEvent.click(macros().getByRole('button', { name: 'Add action to Greeting' }));
      await fireEvent.change(macros().getByLabelText('Action'), { target: { value: action } });
      const field = macros().getByLabelText('Action value');
      if (field instanceof HTMLSelectElement) await fireEvent.change(field, { target: { value } });
      else await fireEvent.input(field, { target: { value } });
      await fireEvent.click(macros().getByRole('button', { name: 'Insert' }));
    };
    await add('open', 'C:\\{my}\\');
    expect(text()).toHaveValue('Hello{do open C:\\{my\\}\\ }');
    expect(macros().queryByLabelText('Action')).not.toBeInTheDocument();
    text().setSelectionRange(0, 5);
    await add('window', 'maximize on');
    await add('system', 'lock');
    expect(text()).toHaveValue('{do window maximize on}{do system lock}{do open C:\\{my\\}\\ }');
    await leave();
    await waitFor(() => expect(native.profiles.macros[0]?.text).toBe(text().value));

    await fireEvent.click(macros().getByRole('button', { name: 'Add action to Greeting' }));
    const offered = within(macros().getByLabelText('Action')).getAllByRole('option');
    expect(offered.map(({ textContent }) => textContent)).not.toContain('Play computer macro');
  });

  it('counts and renames the automations that play a macro', async () => {
    const { native } = await setup((native) => {
      const trigger = { on: 'locked' } as const;
      native.profiles.rules = [{ trigger, action: 'play', value: 'Greeting', enabled: true }];
    });
    expect(macros().getByText('Played by 1 hotkey and 1 automation')).toBeInTheDocument();
    await fireEvent.input(macros().getByLabelText('Macro name'), { target: { value: 'Hi' } });
    await leave();
    await waitFor(() => expect(native.profiles.rules[0]?.value).toBe('Hi'));
  });
});
