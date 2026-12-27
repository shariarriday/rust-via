import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import type { PluginStatus } from '$lib/plugins/model';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import { FakeNative } from '../../test/fake-native';
import PluginsTab from './PluginsTab.svelte';

const EXTERNAL: PluginStatus = {
  id: 'clock',
  name: 'Clock',
  description: 'Shows the time.',
  program: 'python clock.py',
  fields: [],
  enabled: true,
  settings: { hours: 12 },
  readings: null,
  problem: 'python was not found',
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

async function setup(native = new FakeNative()) {
  const toasts = new ToastStore();
  const store = new PluginsStore(native);
  render(PluginsTab, { props: { store, toasts, demo: false } });
  const card = async (name: string) => within(await screen.findByRole('region', { name }));
  const saved = async (id: string) => (await native.plugins()).find((p) => p.id === id)!;
  return { native, store, toasts, card, saved };
}

describe('PluginsTab', () => {
  it('turns a plugin on and shows that it has the light bar', async () => {
    const { card, saved } = await setup();
    const music = await card('Music light');
    expect(music.queryByLabelText('Style')).not.toBeInTheDocument();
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

    it('says that a plugin shows nothing, and lights the keys when asked to', async () => {
      const { card, saved } = await setup(stock(new FakeNative()));
      const music = await card('Music light');
      expect(music.queryByText(/You see nothing/)).not.toBeInTheDocument();
      await fireEvent.click(music.getByRole('switch'));
      expect(await music.findByText(/leaves the keys alone/)).toBeInTheDocument();
      expect(music.queryByRole('button', { name: /Show for/ })).not.toBeInTheDocument();
      await fireEvent.click(music.getByRole('button', { name: 'Light the keys' }));
      expect(music.queryByText(/You see nothing/)).not.toBeInTheDocument();
      expect(music.getByLabelText('Light the keys too')).toBeChecked();
      await waitFor(async () =>
        expect((await saved('music')).settings).toMatchObject({ keys: true }),
      );
    });

    it('says that a plugin needs a light bar when it lights nothing else', async () => {
      const native = stock(new WithExternal());
      native.clock = { ...EXTERNAL, onlyOnStrip: true };
      const { card } = await setup(native);
      const clock = await card('Clock');
      expect(clock.getByText(/the plugin needs one/)).toBeInTheDocument();
      expect(clock.queryByRole('button', { name: 'Light the keys' })).not.toBeInTheDocument();
    });
  });

  it('lets a plugin show for a moment while the window is in front', async () => {
    const { native, toasts, card } = await setup();
    const music = await card('Music light');
    await fireEvent.click(music.getByRole('switch'));
    await fireEvent.click(await music.findByRole('button', { name: 'Show for 5 seconds' }));
    expect(await music.findByRole('button', { name: 'Showing…' })).toBeDisabled();
    expect(native.tried).toEqual(['music']);
    expect(toasts.items).toHaveLength(0);

    const volume = await card('Volume');
    await fireEvent.click(volume.getByRole('switch'));
    await fireEvent.click(await volume.findByRole('button', { name: 'Show for 5 seconds' }));
    await waitFor(() =>
      expect(toasts.items[0]?.message).toBe('Volume has nothing to show at this moment.'),
    );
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
    const ambient = await card('Ambient screen light');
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
    expect(native.tried).toEqual(['signals', 'signals', 'signals']);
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
      notice: 'Every plugin is off, because its settings could not be read',
    };
    const { card } = await setup(native);
    expect((await card('Clock')).getByRole('alert')).toHaveTextContent('speed must be a number');
    expect(screen.getByText(/^Every plugin is off/)).toBeInTheDocument();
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
    await fireEvent.click(system.getByRole('button', { name: 'Move System monitor up' }));
    expect(await system.findByText('On the light bar')).toBeInTheDocument();
    expect(music.queryByText('On the light bar')).not.toBeInTheDocument();

    const signals = await card('Signals');
    expect(signals.getByRole('button', { name: 'Move Signals up' })).toBeDisabled();
    native.orderPlugins = async () => {
      throw new Error('the disk is full');
    };
    await fireEvent.click(signals.getByRole('button', { name: 'Move Signals down' }));
    await waitFor(() => expect(toasts.items[0]?.message).toBe('the disk is full'));
  });

  it('says why nothing shows', async () => {
    const native = new FakeNative();
    native.displaysError = 'needs an X11 session';
    const { store, card } = await setup(native);
    const ambient = await card('Ambient screen light');
    await fireEvent.click(ambient.getByRole('switch'));
    expect(await ambient.findByText('needs an X11 session')).toBeInTheDocument();
    await store.turnOff(true);
    expect(await screen.findByText(/The lights are off/)).toBeInTheDocument();
  });
});
