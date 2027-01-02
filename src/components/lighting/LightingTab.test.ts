import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { createDemoKeyboard } from '$lib/device/demo';
import { Command } from '$lib/via/constants';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { connectedDemo } from '../../test/controller';
import { FakeNative } from '../../test/fake-native';
import { nut65Keyboard } from '../../test/fixtures';
import LightingTab from './LightingTab.svelte';
import MenuControl from './MenuControl.svelte';

describe('Light bar', () => {
  it('leads to the live lights', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    const onlivelights = vi.fn();
    render(LightingTab, { props: { controller, plugins, toasts, onlivelights } });
    const card = within(await screen.findByRole('region', { name: 'Light bar' }));
    await fireEvent.click(card.getByRole('button', { name: 'Open Live lights' }));
    expect(onlivelights).toHaveBeenCalledOnce();
  });
});

describe('Lights out', () => {
  it('turns the lights off while nobody is there, and dims them at night', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    const card = within(await screen.findByRole('region', { name: 'Lights out' }));
    await fireEvent.click(card.getByLabelText(/is locked/));
    await fireEvent.click(card.getByLabelText(/nobody uses/));
    await fireEvent.input(await card.findByLabelText('Off after: 10 min'), {
      target: { value: '20' },
    });
    await fireEvent.click(card.getByLabelText('Dimmer at night'));
    await fireEvent.input(await card.findByLabelText('From'), { target: { value: '23:30' } });
    await waitFor(async () =>
      expect(await plugins.quiet()).toMatchObject({
        locked: true,
        idle: 20,
        night: true,
        from: '23:30',
        to: '07:00',
      }),
    );
  });
});

describe('Lighting scenes', () => {
  async function setup() {
    const native = new FakeNative();
    native.profiles.profiles[0]!.bindings = [
      { trigger: 'F1', action: 'scene', value: 'Calm', when: 'press', enabled: true },
    ];
    native.profiles.scenes = [{ name: 'Calm', lighting: [{ command: [3, 1], value: [40] }] }];
    native.status.scene = 'Calm';
    const profiles = new ProfilesStore(native);
    await profiles.load();
    const demo = await connectedDemo();
    const { controller, plugins, toasts } = demo;
    render(LightingTab, { props: { controller, plugins, profiles, toasts } });
    const card = within(await screen.findByRole('region', { name: 'Lighting scenes' }));
    return { ...demo, native, profiles, card };
  }

  it('saves the look of the keyboard under a name, at once', async () => {
    const { native, profiles, card } = await setup();
    // What is being typed elsewhere is not meant yet.
    profiles.hold();
    profiles.addSnippet();
    const name = card.getByLabelText('Name of the scene');
    expect(card.getByRole('button', { name: 'Save this look' })).toBeDisabled();
    await fireEvent.input(name, { target: { value: 'Film night' } });
    await fireEvent.submit(name.closest('form')!);
    await waitFor(() => expect(native.profiles.scenes).toHaveLength(2));
    expect(native.profiles.scenes[1]!.lighting).toContainEqual({ command: [3, 1], value: [200] });
    expect(native.profiles.snippets).toEqual([]);
    expect(profiles.dirty).toBe(true);
    await waitFor(() => expect(name).toHaveValue(''));

    await fireEvent.input(name, { target: { value: 'Calm' } });
    await fireEvent.click(card.getByRole('button', { name: 'Replace it with this look' }));
    await waitFor(() => expect(native.profiles.scenes[0]!.lighting.length).toBeGreaterThan(1));
    expect(native.profiles.scenes).toHaveLength(2);
  });

  it('renames a scene together with the hotkeys that show it', async () => {
    const { native, profiles, toasts, card } = await setup();
    const name = card.getByLabelText('Scene name');
    await fireEvent.change(name, { target: { value: 'Quiet' } });
    await waitFor(() => expect(native.profiles.scenes[0]!.name).toBe('Quiet'));
    expect(native.profiles.profiles[0]!.bindings[0]!.value).toBe('Quiet');
    expect(profiles.bindings[0]!.value).toBe('Quiet');
    expect(profiles.dirty).toBe(false);

    native.rejectSave = 'a lighting scene has no name';
    const renamed = card.getByLabelText('Scene name');
    await fireEvent.change(renamed, { target: { value: ' ' } });
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('a lighting scene has no name'));
    expect(renamed).toHaveValue('Quiet');
  });

  it('puts a scene on the keyboard, ends it and deletes it', async () => {
    const { native, device, card } = await setup();
    expect(card.getByRole('status')).toHaveTextContent('Calm is shown');
    await fireEvent.click(card.getByRole('button', { name: 'End it' }));
    await waitFor(() => expect(card.queryByRole('status')).not.toBeInTheDocument());
    await fireEvent.click(card.getByRole('button', { name: 'Use Calm' }));
    await waitFor(() => expect(device.customValue('3,1')).toEqual([40]));
    await fireEvent.click(card.getByRole('button', { name: 'Delete Calm' }));
    await waitFor(() => expect(native.profiles.scenes).toEqual([]));
  });
});

describe('LightingTab', () => {
  it('shows the current lighting values', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    expect(screen.getByRole('heading', { name: 'Lighting' })).toBeInTheDocument();
    expect(screen.getByLabelText('Brightness')).toHaveValue('200');
    expect(screen.getByText('78%')).toBeInTheDocument();
    expect(screen.getByLabelText('Effect')).toHaveValue('13');
  });

  it('writes changes to the keyboard and saves them', async () => {
    const { controller, device, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    await fireEvent.input(screen.getByLabelText('Brightness'), { target: { value: '50' } });
    await waitFor(() => expect(device.customValue('3,1')).toEqual([50]));
    await controller.flushPendingWrites();
    expect(device.savedChannels).toContain(3);
  });

  it('hides controls whose showIf condition fails', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    expect(screen.getByLabelText('Effect Speed')).toBeInTheDocument();
    await fireEvent.change(screen.getByLabelText('Effect'), { target: { value: '0' } });
    expect(screen.queryByLabelText('Effect Speed')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Color hue')).not.toBeInTheDocument();
  });

  it('edits the colour with hue and saturation sliders', async () => {
    const { controller, device, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    await fireEvent.input(screen.getByLabelText('Color hue'), { target: { value: '10' } });
    await waitFor(() => expect(device.customValue('3,4')).toEqual([10, 255]));
    await fireEvent.input(screen.getByLabelText('Color saturation'), { target: { value: '20' } });
    await waitFor(() => expect(device.customValue('3,4')).toEqual([10, 20]));
  });

  it('shows the actual light bar shortcuts alongside the preview', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    expect(screen.getByTestId('preview-effect')).toHaveTextContent('Cycle Left Right');
    expect(screen.getByRole('heading', { name: 'Light bar' })).toBeInTheDocument();
    expect(screen.getByText('Next light bar mode')).toBeInTheDocument();
    expect(screen.getByText('Backspace')).toBeInTheDocument();
    expect(screen.getByText('Delete')).toBeInTheDocument();

    await fireEvent.change(screen.getByLabelText('Effect'), { target: { value: '1' } });
    expect(screen.getByTestId('preview-effect')).toHaveTextContent('Solid Color');
  });

  it('uses only the matrix on stock firmware and restores the previous effect', async () => {
    const { controller, device, plugins, toasts } = await connectedDemo(nut65Keyboard());
    render(LightingTab, { props: { controller, plugins, toasts } });
    expect(screen.queryByLabelText('Bar mode')).not.toBeInTheDocument();
    expect(screen.getByText(/needs a key press/)).toBeInTheDocument();
    const effects = screen.getByLabelText('Keys and bar');
    await fireEvent.change(effects, { target: { value: '41' } });
    await controller.flushPendingWrites();
    expect(device.customValue('3,2')).toEqual([41]);
    expect(screen.getByLabelText('Effect')).toHaveValue('41');
    await fireEvent.change(effects, { target: { value: '-1' } });
    await controller.flushPendingWrites();
    expect(device.customValue('3,2')).toEqual([1]);
    expect(device.savedChannels).toEqual([3, 3]);
  });

  it('recognises paired brightness keys on newer Fn layouts', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    await controller.setKeycode(1, 2, 14, 0x7e10);
    expect(screen.queryByText('Brighter')).not.toBeInTheDocument();
    await controller.setKeycode(1, 3, 14, 0x7e11);
    expect(screen.getByText('Brighter', { selector: 'span' })).toBeVisible();
    expect(screen.getByText('Dimmer', { selector: 'span' })).toBeVisible();
  });

  it('changes the bar independently on compatible firmware', async () => {
    const { controller, device, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    const mode = screen.getByLabelText('Bar mode');
    const brightness = screen.getByLabelText('Bar brightness');
    await fireEvent.change(mode, { target: { value: '12' } });
    expect(brightness).toBeDisabled();
    await fireEvent.change(mode, { target: { value: '9' } });
    await fireEvent.input(brightness, { target: { value: '2' } });
    const music = screen.getByRole('switch', { name: 'Music mode' });
    await fireEvent.click(music);
    expect(mode).toBeDisabled();
    await controller.flushPendingWrites();
    expect(device.customValue('76,66')).toEqual([82, 86, 1, 9, 1, 1]);
    expect(device.customValue('3,2')).toEqual([13]);
    expect(device.savedChannels).not.toContain(3);
    await fireEvent.click(music);
    expect(mode).toHaveValue('9');
    await fireEvent.change(screen.getByLabelText('Effect'), { target: { value: '36' } });
    expect(mode).toBeDisabled();
    await controller.flushPendingWrites();
  });

  it('only remaps the selected key after an explicit assignment', async () => {
    const { controller, device, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    await fireEvent.click(screen.getByText('Assign a shortcut'));
    await fireEvent.change(screen.getByLabelText('Shortcut key'), { target: { value: '1' } });
    expect(screen.getByText(/Replaces KC_F1 on layer 1/)).toBeInTheDocument();
    expect(device.receivedReports.some((r) => r[0] === Command.DynamicKeymapSetKeycode)).toBe(
      false,
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Assign key' }));
    await waitFor(() => expect(device.keymap[1]?.[0]?.[1]).toBe(controller.codec?.parse('RL_MOD')));
    expect(device.keymap[0]?.[0]?.[1]).toBe(controller.codec?.parse('KC_1'));
    expect(device.savedChannels).toEqual([]);
  });

  it('applies colour presets', async () => {
    const { controller, device, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    await fireEvent.click(screen.getByRole('button', { name: 'Green' }));
    await waitFor(() => expect(device.customValue('3,4')).toEqual([85, 255]));
    expect(screen.getByRole('button', { name: 'Green' })).toHaveAttribute('aria-pressed', 'true');

    await fireEvent.click(screen.getByRole('button', { name: 'White' }));
    await waitFor(() => expect(device.customValue('3,4')).toEqual([0, 0]));
    expect(screen.getByRole('button', { name: 'White' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('shows the colours that the LEDs report, on firmware that tells them', async () => {
    const leds = Array.from({ length: 151 }, (_, i) => ({ r: i === 56 ? 255 : 0, g: 0, b: 0 }));
    const { controller, plugins, toasts } = await connectedDemo(
      nut65Keyboard({
        leds,
        customValues: { '3,1': [128], '3,2': [1], '76,66': [82, 86, 1, 9, 4, 0] },
      }),
    );
    const { container } = render(LightingTab, { props: { controller, plugins, toasts } });
    await waitFor(() =>
      expect(screen.getByTestId('preview-source')).toHaveTextContent('Live from the keyboard'),
    );
    const lit = [...container.querySelectorAll('.glowing')];
    // LED 56 is under Esc, the first key.
    expect(lit).toEqual([container.querySelector('.key')]);
  });

  it('says how it knows the colours', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    const source = screen.getByTestId('preview-source');
    expect(source).toHaveTextContent('Calculated');
    await fireEvent.change(screen.getByLabelText('Effect'), { target: { value: '23' } });
    expect(source).toHaveTextContent('Approximate');
    await fireEvent.change(screen.getByLabelText('Effect'), { target: { value: '41' } });
    expect(source).toHaveTextContent('lights up as you type');
  });

  it('follows lighting changed with the keyboard itself', async () => {
    const { controller, device, plugins, toasts } = await connectedDemo();
    render(LightingTab, { props: { controller, plugins, toasts } });
    device.setCustomValue('3,2', [5]);
    await waitFor(() => expect(screen.getByLabelText('Effect')).toHaveValue('5'), {
      timeout: 2500,
    });
  });

  it('locks lighting while it is off, so "off" is never saved on the keyboard', async () => {
    const { controller, plugins, toasts } = await connectedDemo();
    const { container } = render(LightingTab, { props: { controller, plugins, toasts } });
    await plugins.turnOff(true);
    await waitFor(() => expect(screen.getByLabelText('Effect')).toBeDisabled());
    expect(screen.getByTestId('preview-source')).toHaveTextContent('Lights off');
    expect(container.querySelector('.glowing')).toBeNull();
    await plugins.turnOff(false);
    await waitFor(() => expect(screen.getByLabelText('Effect')).toBeEnabled());
  });

  it('marks controls the firmware does not support', async () => {
    const device = createDemoKeyboard();
    const { controller } = await connectedDemo(device);
    render(MenuControl, {
      props: {
        control: {
          kind: 'control',
          id: 'x',
          label: 'Mystery',
          type: 'toggle',
          command: [0, 1],
          width: 1,
          min: 0,
          max: 1,
          choices: [
            { label: 'Off', value: 0 },
            { label: 'On', value: 1 },
          ],
          showIf: null,
        },
        value: undefined,
        unsupported: true,
        codec: controller.codec,
        onchange: () => undefined,
      },
    });
    expect(screen.getByRole('switch')).toBeDisabled();
    expect(screen.getByText(/Not available/)).toBeInTheDocument();
  });
});
