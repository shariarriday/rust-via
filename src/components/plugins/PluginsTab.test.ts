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
  enabled: true,
  settings: { hours: 12 },
  readings: null,
  problem: 'python was not found',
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

  it('gives the lights to the plugin that is higher in the list', async () => {
    const { native, toasts, card } = await setup();
    const music = await card('Music light');
    const system = await card('System monitor');
    for (const plugin of [music, system]) await fireEvent.click(plugin.getByRole('switch'));
    expect(await music.findByText('On the light bar')).toBeInTheDocument();
    await fireEvent.click(system.getByRole('button', { name: 'Move System monitor up' }));
    expect(await system.findByText('On the light bar')).toBeInTheDocument();
    expect(music.queryByText('On the light bar')).not.toBeInTheDocument();

    const progress = await card('Progress');
    expect(progress.getByRole('button', { name: 'Move Progress up' })).toBeDisabled();
    native.orderPlugins = async () => {
      throw new Error('the disk is full');
    };
    await fireEvent.click(progress.getByRole('button', { name: 'Move Progress down' }));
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
