import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { PluginStatus } from '$lib/plugins/model';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import { FakeNative, newProfile } from '../../test/fake-native';
import PluginsTab from './PluginsTab.svelte';

const EXTERNAL: PluginStatus = {
  id: 'clock',
  name: 'Clock',
  description: 'Shows the time.',
  program: 'python clock.py',
  fields: [],
  enabled: true,
  begun: true,
  settings: { hours: 12 },
  readings: null,
  problem: 'python was not found',
  showing: false,
  onlyOnStrip: false,
};

class WithExternal extends FakeNative {
  clock = EXTERNAL;

  override async plugins() {
    return [...(await super.plugins()), this.clock];
  }

  override async configurePlugin(id: string, settings: object) {
    if (id === 'clock') this.clock = { ...this.clock, settings };
    else await super.configurePlugin(id, settings);
  }
}

async function setup(native = new FakeNative(), musicKeys?: string | null) {
  const toasts = new ToastStore();
  const store = new PluginsStore(native);
  const profiles = new ProfilesStore(native);
  await profiles.load();
  const props = { store, toasts, demo: false, profiles, musicKeys };
  let { unmount } = render(PluginsTab, { props });
  /** Goes to another tab and back. */
  const comeBack = async () => {
    unmount();
    // Nobody is back before what was typed last has been tried.
    await new Promise((resolve) => setTimeout(resolve));
    ({ unmount } = render(PluginsTab, { props }));
  };
  const card = async (name: string) => within(await screen.findByRole('region', { name }));
  const saved = async (id: string) => (await native.plugins()).find((p) => p.id === id)!;
  return { native, store, profiles, toasts, card, saved, comeBack };
}

describe('PluginsTab', () => {
  it('turns a plugin on and shows that it has the light bar', async () => {
    const { card, saved } = await setup();
    const music = await card('Music light');
    // One line, until it is on.
    expect(
      music.getByText('The light bar moves with the sound your computer plays.'),
    ).toBeVisible();
    expect(music.queryByLabelText('Style')).not.toBeInTheDocument();
    expect(music.queryByRole('button')).not.toBeInTheDocument();
    await fireEvent.click(music.getByRole('switch'));
    expect(await music.findByLabelText('Style')).toHaveValue('spectrum');
    expect(music.getByText('On the light bar')).toBeInTheDocument();
    expect((await saved('music')).enabled).toBe(true);
  });

  it('says when there is no keyboard to draw on, and works all the same', async () => {
    const native = new FakeNative();
    const { lightsStatus } = native;
    native.lightsStatus = async () => ({ ...(await lightsStatus.call(native)), strip: 'idle' });
    const { card, saved } = await setup(native);
    const music = await card('Music light');
    expect(screen.getByRole('status')).toHaveTextContent('No keyboard is connected');
    await fireEvent.click(music.getByRole('switch'));
    await waitFor(async () => expect((await saved('music')).enabled).toBe(true));
  });

  describe('on a keyboard without a light bar for the app', () => {
    const stock = <T extends FakeNative>(native: T) => {
      native.lights = { strip: 'unsupported', owner: null, frame: null };
      return native;
    };

    it('lights the keys the first time one is on, says so, and shows it', async () => {
      const { native, toasts, card, saved } = await setup(stock(new FakeNative()), 'Fn + Delete');
      const music = await card('Music light');
      await fireEvent.click(music.getByRole('switch'));
      expect(await music.findByRole('button', { name: 'Showing…' })).toBeDisabled();
      expect(native.tried).toEqual(['music']);
      expect(music.getByText(/so this lights the keys instead/)).toBeVisible();
      expect(music.getByLabelText('Light the keys too')).toBeChecked();
      expect((await saved('music')).settings).toMatchObject({ keys: true, style: 'spectrum' });
      expect(music.getByText(/has a music mode of its own/)).toHaveTextContent(
        "which listens with the keyboard's microphone: press Fn + Delete.",
      );
      expect(toasts.items).toHaveLength(0);
    });

    it('shows at once what a hotkey changed, and does not undo it', async () => {
      const native = stock(new FakeNative());
      const { store, card, saved } = await setup(native);
      const music = await card('Music light');
      // With a hotkey or from a script, while the tab is open.
      await native.turnOnPlugin('music');
      await store.refresh();
      expect(await music.findByLabelText('Light the keys too')).toBeChecked();
      expect(music.queryByText(/You see nothing/)).not.toBeInTheDocument();
      await fireEvent.change(music.getByLabelText('Style'), { target: { value: 'pulse' } });
      await waitFor(async () =>
        expect((await saved('music')).settings).toMatchObject({ style: 'pulse', keys: true }),
      );
    });

    it('leaves it to the user from then on', async () => {
      const native = stock(new FakeNative());
      const { card, saved } = await setup(native, null);
      const music = await card('Music light');
      const flip = () => fireEvent.click(music.getByRole('switch'));
      await flip();
      await music.findByRole('button', { name: 'Showing…' });
      await fireEvent.click(music.getByLabelText('Light the keys too'));
      await waitFor(async () =>
        expect((await saved('music')).settings).toMatchObject({ keys: false }),
      );
      await flip();
      await waitFor(async () => expect((await saved('music')).enabled).toBe(false));
      await flip();
      expect(await music.findByText(/the keys are left alone/)).toBeInTheDocument();
      expect((await saved('music')).settings).toMatchObject({ keys: false });
      expect(native.tried).toEqual(['music']);
      expect(music.getByText(/give it a key in the Lighting tab/)).toBeInTheDocument();
    });

    it('says that one shows nothing, and lights the keys when asked to', async () => {
      const native = stock(new FakeNative());
      // Not by the user's hand: from a backup.
      await native.enablePlugin('music', true);
      const { card, saved } = await setup(native);
      const music = await card('Music light');
      expect(await music.findByText(/the keys are left alone/)).toBeInTheDocument();
      expect(music.queryByRole('button', { name: /Show for/ })).not.toBeInTheDocument();
      await fireEvent.click(music.getByRole('button', { name: 'Light the keys' }));
      expect(music.queryByText(/You see nothing/)).not.toBeInTheDocument();
      expect(music.getByLabelText('Light the keys too')).toBeChecked();
      await waitFor(async () =>
        expect((await saved('music')).settings).toMatchObject({ keys: true }),
      );
    });

    it('says that one needs a light bar when it lights nothing else', async () => {
      const native = stock(new WithExternal());
      native.clock = { ...EXTERNAL, onlyOnStrip: true };
      const { card } = await setup(native);
      const clock = await card('Clock');
      expect(clock.getByText(/and this needs one/)).toBeInTheDocument();
      expect(clock.queryByRole('button', { name: 'Light the keys' })).not.toBeInTheDocument();
    });
  });

  it('lets a plugin show for a moment while the window is in front', async () => {
    const native = new FakeNative();
    for (const id of ['music', 'volume']) await native.enablePlugin(id, true);
    const { toasts, card } = await setup(native);
    const music = await card('Music light');
    await fireEvent.click(await music.findByRole('button', { name: 'Show for 5 seconds' }));
    expect(await music.findByRole('button', { name: 'Showing…' })).toBeDisabled();
    expect(native.tried).toEqual(['music']);
    expect(toasts.items).toHaveLength(0);

    const volume = await card('Volume');
    expect(volume.getByText('Nothing to show now')).toBeInTheDocument();
    await fireEvent.click(await volume.findByRole('button', { name: 'Show for 5 seconds' }));
    await waitFor(() =>
      expect(toasts.items[0]?.message).toBe('Volume has nothing to show at this moment.'),
    );
  });

  it('says what one that was just turned on waits for', async () => {
    const { native, toasts, card } = await setup();
    const volume = await card('Volume');
    await fireEvent.click(volume.getByRole('switch'));
    await waitFor(
      () => expect(toasts.items[0]?.message).toMatch(/It shows by itself as soon as it has.$/),
      { timeout: 3000 },
    );
    expect(new Set(native.tried)).toEqual(new Set(['volume']));
    expect(volume.getByRole('button', { name: 'Show for 5 seconds' })).toBeEnabled();
  });

  it('says that everything is paused, and promises nothing', async () => {
    const native = new FakeNative();
    native.status = { ...native.status, paused: true };
    native.lights = { strip: 'unsupported' };
    const { toasts, card } = await setup(native);
    const volume = await card('Volume');
    expect(screen.getByRole('status')).toHaveTextContent('Everything is paused, so nothing shows.');
    await fireEvent.click(volume.getByRole('switch'));
    expect(await volume.findByText('Paused')).toBeInTheDocument();
    expect(volume.queryByRole('button', { name: /Show for/ })).not.toBeInTheDocument();
    expect(native.tried).toEqual([]);
    expect(toasts.items).toEqual([]);

    native.setStatus({ paused: false });
    expect(await volume.findByText('Nothing to show now')).toBeInTheDocument();
  });

  it('tells screen readers that the switch unfolds the settings', async () => {
    const { card } = await setup();
    const music = await card('Music light');
    const box = music.getByRole('switch');
    expect(box).toHaveAttribute('aria-expanded', 'false');
    expect(box).not.toHaveAttribute('aria-controls');
    await fireEvent.click(box);
    const body = await music.findByRole('group', { name: 'Music light: settings' });
    expect(box).toHaveAttribute('aria-expanded', 'true');
    expect(box).toHaveAttribute('aria-controls', body.id);
    expect(within(body).getByLabelText('Style')).toBeInTheDocument();
  });

  describe('the screen light', () => {
    const own = {
      display: 1,
      mode: 'average',
      rate: 5,
      smoothing: 60,
      saturation: 150,
      followBrightness: false,
    } as const;

    it('has the settings for profiles that match the screen, also while it is off', async () => {
      const native = new FakeNative();
      native.profiles.profiles.push(newProfile('Film', { apps: ['vlc'], matchScreen: true }));
      const { card, saved } = await setup(native);
      const light = await card('Screen light');
      expect(light.getByRole('switch')).not.toBeChecked();
      expect(light.getByText(/The profile Film matches .* also while this is off/)).toBeVisible();
      const display = light.getByLabelText('Display');
      await waitFor(() =>
        expect(
          within(display)
            .getAllByRole('option')
            .map((o) => o.textContent),
        ).toEqual(['Display 1: DP-1, 2560×1440 (primary)', 'Display 2: HDMI-1, 1920×1080']),
      );
      // It lights the keys by itself only while it is on.
      expect(light.queryByLabelText('Light the keys too')).not.toBeInTheDocument();
      expect(light.queryByRole('button', { name: /Show for/ })).not.toBeInTheDocument();
      await fireEvent.change(display, { target: { value: '1' } });
      await fireEvent.change(light.getByLabelText('Colour of the keys'), {
        target: { value: 'edge' },
      });
      await fireEvent.click(light.getByLabelText('Keys as bright as the screen'));
      await waitFor(async () =>
        expect(await saved('ambient')).toMatchObject({
          enabled: false,
          settings: { display: 1, mode: 'edge', followBrightness: true, keys: false },
        }),
      );
    });

    it('is one line while nobody uses it', async () => {
      const { card } = await setup();
      expect((await card('Screen light')).queryByLabelText('Display')).not.toBeInTheDocument();
    });

    it('takes over from the way profiles had of their own', async () => {
      const native = new FakeNative();
      native.profiles.profiles[0]!.matchScreen = true;
      native.profiles.screen = { ...native.profiles.screen, ...own };
      const { card } = await setup(native);
      const light = await card('Screen light');
      expect(light.getByText(/display 2, the average colour, 5 times a second/)).toBeVisible();
      const button = () => light.getByRole('button', { name: 'Use these settings for them too' });
      native.rejectSave = 'the disk is full';
      await fireEvent.click(button());
      expect(await light.findByRole('alert')).toHaveTextContent('the disk is full');
      await fireEvent.click(button());
      const said = await light.findByText(/Done\. Profiles .* The profile Default matches/);
      // The button is gone: the focus is on what came of it.
      await waitFor(() => expect(said).toHaveFocus());
      expect(native.shared).toEqual([true]);
      expect(light.queryByRole('alert')).not.toBeInTheDocument();
    });
  });

  it('applies settings by itself and explains refused ones', async () => {
    const { native, card, saved } = await setup();
    const music = await card('Music light');
    await fireEvent.click(music.getByRole('switch'));
    await fireEvent.change(await music.findByLabelText('Style'), { target: { value: 'pulse' } });
    await fireEvent.click(music.getByLabelText('Rainbow colours'));
    await waitFor(async () =>
      expect((await saved('music')).settings).toMatchObject({ style: 'pulse', rainbow: false }),
    );
    native.rejectSave = 'the sensitivity must be 25 to 400 %';
    await fireEvent.input(music.getByLabelText(/Sensitivity/), { target: { value: '400' } });
    expect(await music.findByRole('alert')).toHaveTextContent('the sensitivity must be');
  });

  it('applies an edit that is still waiting when the tab is left', async () => {
    const { card, saved } = await setup();
    const ambient = await card('Screen light');
    await fireEvent.click(ambient.getByRole('switch'));
    const display = await ambient.findByLabelText('Display');
    await waitFor(() => expect(within(display).getAllByRole('option')).toHaveLength(2));
    await fireEvent.change(display, { target: { value: '1' } });
    document.body.innerHTML = '';
    await waitFor(async () =>
      expect((await saved('ambient')).settings).toMatchObject({ display: 1 }),
    );
  });

  it('shows usage limits and how to connect the tools', async () => {
    const { card } = await setup();
    const usage = await card('Claude and Codex limits');
    await fireEvent.click(usage.getByRole('switch'));
    expect(await usage.findByText('Claude · 35% used')).toBeInTheDocument();
    await fireEvent.change(usage.getByLabelText('Show'), { target: { value: 'codex' } });
    expect(usage.queryByText('Claude · 35% used')).not.toBeInTheDocument();
    await fireEvent.change(usage.getByLabelText('Measure'), { target: { value: 'task' } });
    expect(usage.getByText('Codex · 60% complete')).toBeInTheDocument();
    await fireEvent.change(usage.getByLabelText('Setup instructions'), {
      target: { value: 'codex' },
    });
    expect(usage.getByLabelText<HTMLTextAreaElement>('Usage integration JSON').value).toContain(
      '--usage codex busy',
    );
  });

  it('edits the settings of other plugins as JSON', async () => {
    const { card, saved } = await setup(new WithExternal());
    const clock = await card('Clock');
    expect(clock.getByText('python clock.py')).toBeInTheDocument();
    expect(clock.getByText('python was not found')).toBeInTheDocument();
    const settings = clock.getByLabelText('Settings of Clock');
    await fireEvent.input(settings, { target: { value: '{"hours": ' } });
    expect(clock.getAllByText(/JSON|input/i).length).toBeGreaterThan(0);
    await fireEvent.input(settings, { target: { value: '{"hours": 24}' } });
    await waitFor(async () => expect((await saved('clock')).settings).toEqual({ hours: 24 }));
    expect(await screen.findByText(/rust-via\/plugins/)).toBeInTheDocument();
  });

  it('keeps JSON that is not right yet for when the tab is back, until it is put back', async () => {
    const { native, card, saved, comeBack } = await setup(new WithExternal());
    const field = async () => (await card('Clock')).getByLabelText('Settings of Clock');
    const type = async (value: string) => fireEvent.input(await field(), { target: { value } });
    const putBack = { name: 'Put the last right ones back' };
    await type('{"hours": ');
    await comeBack();
    expect(await field()).toHaveValue('{"hours": ');
    expect((await card('Clock')).getByText(/JSON|input/i)).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', putBack));
    expect(await field()).toHaveValue('{\n  "hours": 12\n}');
    expect(screen.queryByRole('button', putBack)).not.toBeInTheDocument();

    // The plugin may refuse it, also only after the tab is gone.
    const refused = vi.spyOn(native, 'configurePlugin').mockRejectedValue(new Error('too many'));
    await type('{"hours": 99}');
    await comeBack();
    expect(refused).toHaveBeenCalledOnce();
    expect(await field()).toHaveValue('{"hours": 99}');
    expect(await screen.findByText('too many')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', putBack));
    expect(screen.queryByText('too many')).not.toBeInTheDocument();
    refused.mockRestore();
    await type('{"hours": 24}');
    await waitFor(async () => expect((await saved('clock')).settings).toEqual({ hours: 24 }));
    await comeBack();
    expect(await field()).toHaveValue('{\n  "hours": 24\n}');
  });

  it('shows a form for plugins that describe their settings', async () => {
    const native = new WithExternal();
    native.clock = {
      ...EXTERNAL,
      settings: { tint: '#ff0000', speed: 5, blink: false, face: 'round', title: 'Now' },
      fields: [
        { key: 'tint', label: 'Tint', type: 'color' },
        { key: 'speed', label: 'Speed', type: 'number', min: 0, max: 10, step: 1, unit: 'x' },
        { key: 'blink', label: 'Blink', type: 'switch' },
        {
          key: 'face',
          label: 'Face',
          type: 'choice',
          choices: [
            { value: 'round', label: 'Round' },
            { value: 'square', label: 'Square' },
          ],
        },
        { key: 'title', label: 'Title', type: 'text' },
      ],
    };
    native.folder = {
      path: '/plugins',
      problems: ['/plugins/old: the command is missing'],
      notice: null,
    };
    const { card, saved } = await setup(native);
    const clock = await card('Clock');
    expect(clock.queryByLabelText('Settings of Clock')).not.toBeInTheDocument();
    await fireEvent.input(clock.getByLabelText('Tint'), { target: { value: '#00ff00' } });
    await fireEvent.input(clock.getByLabelText('Speed: 5x'), { target: { value: '7' } });
    await fireEvent.click(clock.getByLabelText('Blink'));
    await fireEvent.change(clock.getByLabelText('Face'), { target: { value: 'square' } });
    await fireEvent.input(clock.getByLabelText('Title'), { target: { value: 'Time' } });
    await waitFor(async () =>
      expect((await saved('clock')).settings).toEqual({
        tint: '#00ff00',
        speed: 7,
        blink: true,
        face: 'square',
        title: 'Time',
      }),
    );
    expect(screen.getByText(/the command is missing/)).toBeInTheDocument();
  });

  it('flashes the lights to try a signal', async () => {
    const { native, card } = await setup();
    const signals = await card('Signals');
    await fireEvent.click(signals.getByRole('switch'));
    await fireEvent.change(await signals.findByLabelText('Signal colour'), {
      target: { value: 'blue' },
    });
    for (const name of ['Flash', 'Flash and stay', 'End it']) {
      await fireEvent.click(signals.getByRole('button', { name }));
    }
    await waitFor(() => expect(native.signals).toEqual(['blue', 'blue stay', 'off']));
    expect(new Set(native.tried)).toEqual(new Set(['signals']));
    expect(signals.getByLabelText<HTMLTextAreaElement>('Signal hooks JSON').value).toContain(
      '--signal green',
    );
    native.rejectSave = 'the disk is full';
    await fireEvent.click(signals.getByRole('button', { name: 'Flash' }));
    expect(await signals.findByRole('alert')).toHaveTextContent('the disk is full');
  });

  it('runs a focus timer and watches the microphone', async () => {
    const { card, saved } = await setup();
    const timer = await card('Focus timer');
    await fireEvent.click(timer.getByRole('switch'));
    expect(await timer.findByRole('status')).toHaveTextContent('Work · 17:00 left');
    // Nothing to show there without the firmware extension.
    expect(timer.queryByLabelText(/keys 1 to 0/)).not.toBeInTheDocument();
    await fireEvent.input(timer.getByLabelText(/^Work:/), { target: { value: '50' } });
    await waitFor(async () => expect((await saved('timer')).settings).toMatchObject({ work: 50 }));

    const microphone = await card('Microphone');
    await fireEvent.click(microphone.getByRole('switch'));
    expect(await microphone.findByRole('status')).toHaveTextContent('No program listens.');
    await fireEvent.click(microphone.getByLabelText('Show it while muted too'));
    expect(microphone.queryByLabelText('Muted colour')).not.toBeInTheDocument();
  });

  it('shows temperatures and colours the lights by them', async () => {
    const { card, saved } = await setup();
    const system = await card('System monitor');
    await fireEvent.click(system.getByRole('switch'));
    expect(await system.findByText('64 °C · 38% busy')).toBeInTheDocument();
    await fireEvent.input(system.getByLabelText(/Hot above/), { target: { value: '95' } });
    await waitFor(async () => expect((await saved('system')).settings).toMatchObject({ hot: 95 }));
    await fireEvent.change(system.getByLabelText('Follow'), { target: { value: 'load' } });
    expect(system.queryByLabelText(/Hot above/)).not.toBeInTheDocument();
    expect(system.getByLabelText('Busy colour')).toHaveValue('#ff1800');
  });

  it('lists what is under way', async () => {
    const { native, store, card, saved } = await setup();
    const progress = await card('Progress');
    await fireEvent.click(progress.getByRole('switch'));
    const list = await progress.findByRole('list', { name: 'Under way' });
    expect(within(list).getByText('File Explorer · 42%')).toBeInTheDocument();
    expect(within(list).getByText('A song · 25%')).toBeInTheDocument();
    await fireEvent.click(progress.getByLabelText('The song or film that plays'));
    await waitFor(async () =>
      expect((await saved('progress')).settings).toMatchObject({ tasks: true, media: false }),
    );
    const quiet = (await native.plugins()).map((plugin) =>
      plugin.id === 'progress' ? { ...plugin, readings: { tasks: [], media: null } } : plugin,
    );
    native.plugins = async () => quiet;
    await store.refresh();
    expect(await progress.findByText(/Nothing is under way/)).toBeInTheDocument();
  });

  it('says why plugins are off, also those that are not in use', async () => {
    const native = new WithExternal();
    native.clock = { ...EXTERNAL, enabled: false, problem: 'speed must be a number' };
    native.folder = {
      ...native.folder,
      notice: 'Every live light is off, because their settings could not be read',
    };
    const { card } = await setup(native);
    expect((await card('Clock')).getByRole('alert')).toHaveTextContent('speed must be a number');
    expect(screen.getByText(/^Every live light is off/)).toBeInTheDocument();
  });

  it('gives programs that want attention a colour', async () => {
    const { card, saved } = await setup();
    const plugin = await card('Notifications');
    await fireEvent.click(plugin.getByRole('switch'));
    expect(await plugin.findByRole('status')).toHaveTextContent('Nothing waits for you.');
    await fireEvent.click(plugin.getByRole('button', { name: '+ Discord.exe' }));
    expect(plugin.queryByRole('button', { name: '+ Discord.exe' })).not.toBeInTheDocument();
    await fireEvent.input(plugin.getByLabelText('Colour of Discord.exe'), {
      target: { value: '#0000ff' },
    });
    const add = plugin.getByLabelText('Program to add');
    await fireEvent.input(add, { target: { value: 'discord' } });
    await fireEvent.submit(add.closest('form')!);
    await fireEvent.input(add, { target: { value: 'Mail' } });
    await fireEvent.submit(add.closest('form')!);
    await fireEvent.click(plugin.getByRole('button', { name: 'Remove Mail' }));
    await fireEvent.click(plugin.getByLabelText('Show every other program too'));
    expect(plugin.queryByLabelText('Colour of the others')).not.toBeInTheDocument();
    await waitFor(async () =>
      expect((await saved('notifications')).settings).toMatchObject({
        apps: [{ app: 'Discord.exe', color: '#0000ff' }],
        others: false,
      }),
    );
  });

  it('gives the language in use a colour', async () => {
    const { card, saved } = await setup();
    const plugin = await card('Keyboard language');
    await fireEvent.click(plugin.getByRole('switch'));
    expect(await plugin.findByRole('status')).toHaveTextContent(
      'You type in English (United States).',
    );
    await fireEvent.click(plugin.getByRole('button', { name: 'Give it a colour' }));
    expect(plugin.queryByRole('button', { name: 'Give it a colour' })).not.toBeInTheDocument();
    expect(plugin.getByLabelText('Colour of English (United States)')).toBeInTheDocument();
    await waitFor(async () =>
      expect((await saved('language')).settings).toMatchObject({
        languages: [{ language: 'en-US', color: '#00a0ff' }],
      }),
    );
  });

  it('gives the lights to the plugin that is higher in the list', async () => {
    const { native, toasts, card } = await setup();
    const music = await card('Music light');
    const system = await card('System monitor');
    for (const plugin of [music, system]) await fireEvent.click(plugin.getByRole('switch'));
    expect(await music.findByText('On the light bar')).toBeInTheDocument();
    await fireEvent.click(await system.findByRole('button', { name: 'Move System monitor up' }));
    expect(await system.findByText(/^On the light bar/)).toBeInTheDocument();
    expect(music.queryByText('On the light bar')).not.toBeInTheDocument();
    expect(music.getByText('Waits: System monitor goes first')).toBeInTheDocument();
    expect(system.getByRole('button', { name: 'Move System monitor up' })).toBeDisabled();
    native.orderPlugins = async () => {
      throw new Error('the disk is full');
    };
    await fireEvent.click(system.getByRole('button', { name: 'Move System monitor down' }));
    await waitFor(() => expect(toasts.items[0]?.message).toBe('the disk is full'));
  });

  it('says why nothing shows', async () => {
    const native = new FakeNative();
    native.displaysError = 'needs an X11 session';
    const { store, card } = await setup(native);
    const ambient = await card('Screen light');
    await fireEvent.click(ambient.getByRole('switch'));
    expect(await ambient.findByText('needs an X11 session')).toBeInTheDocument();
    await store.turnOff(true);
    expect(await screen.findByText(/The lights are off/)).toBeInTheDocument();
  });
});
