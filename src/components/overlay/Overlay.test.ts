import { render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
import { DefinitionRegistry } from '$lib/definition/registry';
import { createDemoKeyboard } from '$lib/device/demo';
import type { Binding } from '$lib/profiles/model';
import { FakeNative } from '../../test/fake-native';
import { GERMAN } from '../../test/fixtures';
import Overlay from './Overlay.svelte';

const binding = (trigger: string, value: string, change: Partial<Binding> = {}): Binding => ({
  trigger,
  action: 'open',
  value,
  when: 'press',
  enabled: true,
  ...change,
});

function setup() {
  const native = new FakeNative();
  const [general] = native.profiles.profiles;
  general!.bindings = [
    binding('DEL', 'calc'),
    binding('F1', 'help'),
    binding('CAPS', 'ESC', { action: 'remap', when: 'tap' }),
    binding('Ctrl+Shift+F2', 'notes'),
    binding('F3', 'nothing', { enabled: false }),
    binding('SPACE+J', 'music'),
    // Only begun, and so not at work.
    binding('F5', ''),
    binding('', 'mail'),
  ];
  native.profiles.profiles.push({
    ...structuredClone(general!),
    name: 'Code',
    apps: ['code'],
    bindings: [binding('DEL', 'terminal')],
  });
  const registry = new DefinitionRegistry(null, BUILTIN_DEFINITIONS);
  return { native, show: () => render(Overlay, { props: { native, registry } }) };
}

describe('Overlay', () => {
  it('draws the hotkeys of the app in front on the keyboard', async () => {
    const { native, show } = setup();
    native.plug(createDemoKeyboard());
    native.setStatus({ profile: 'Code' });
    show();
    const keyboard = await screen.findByRole('group', { name: 'Hotkeys' });
    expect(keyboard).toHaveTextContent('Open terminal');
    expect(keyboard).not.toHaveTextContent('Open calc');
    expect(keyboard).toHaveTextContent('Escape');
    // This keyboard has F1 on another layer only, so there is nowhere to draw it.
    expect(screen.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
      'F1 Open help',
      'Ctrl+Shift+F2 Open notes',
      'SPACE+J Open music',
    ]);
    // Both of its keys are marked, as neither does this by itself.
    const key = (name: RegExp) => within(keyboard).getByRole('img', { name }).parentElement;
    expect(key(/^J$/)).not.toHaveClass('unused');
    expect(key(/^Space$/)).not.toHaveClass('unused');
    expect(key(/^K$/)).toHaveClass('unused');
    expect(screen.queryByText(/nothing/)).not.toBeInTheDocument();

    // Shown again for another app.
    native.setStatus({ profile: 'Default', app: 'firefox' });
    native.showOverlay();
    await waitFor(() => expect(keyboard).toHaveTextContent('Open calc'));
    expect(screen.getByText('for firefox')).toBeInTheDocument();
  });

  it('shows no hotkeys that rest, where a profile is alone', async () => {
    const { native, show } = setup();
    native.plug(createDemoKeyboard());
    native.profiles.profiles[1]!.onlyOwnHotkeys = true;
    native.setStatus({ profile: 'Code' });
    show();
    const keyboard = await screen.findByRole('group', { name: 'Hotkeys' });
    expect(keyboard).toHaveTextContent('Open terminal');
    expect(within(keyboard).getByRole('img', { name: /^Caps/ }).parentElement).toHaveClass(
      'unused',
    );
    expect(screen.queryByRole('list', { name: 'Shortcuts' })).not.toBeInTheDocument();
  });

  it('draws the layer whose key is held', async () => {
    const { native, show } = setup();
    native.plug(createDemoKeyboard());
    native.shown = { show: 'layer', layer: 1, below: [0] };
    show();
    // Already on the screen when the page loads.
    const keyboard = await screen.findByRole('group', { name: 'Layer 1 · Windows Fn' });
    const key = (name: string) => within(keyboard).getByRole('img', { name });
    expect(key('KC_F2: F2')).toHaveTextContent('F2');
    // A hotkey on this layer, and a key that shows through from the base layer.
    expect(key('Open help')).toHaveTextContent('Open help');
    expect(key('KC_TAB: Tab').parentElement).toHaveClass('below');
    expect(key('KC_F2: F2').parentElement).not.toHaveClass('below');
    expect(screen.queryByRole('list', { name: 'Shortcuts' })).not.toBeInTheDocument();

    native.showOverlay({ show: 'layer', layer: 3, below: [2, 0] });
    expect(await screen.findByRole('heading', { name: 'Layer 3 · Mac Fn' })).toBeInTheDocument();
    // The hotkeys take turns with it.
    native.showOverlay();
    expect(await screen.findByRole('group', { name: 'Hotkeys' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Default' })).toBeInTheDocument();
  });

  it('draws the keys with the layout in use by then', async () => {
    const { native, show } = setup();
    native.plug(createDemoKeyboard());
    native.shown = { show: 'layer', layer: 1, below: [0] };
    show();
    const name = 'KC_Y: Z (Y on a US keyboard)';
    expect(await screen.findByRole('img', { name: 'KC_Y: Y' })).toBeInTheDocument();
    native.legends = GERMAN;
    native.showOverlay(native.shown);
    expect(await screen.findByRole('img', { name })).toHaveTextContent('Z');
    // As chosen in the settings.
    localStorage.setItem('rust-via.legends', 'us');
    native.showOverlay(native.shown);
    expect(await screen.findByRole('img', { name: 'KC_Y: Y' })).toBeInTheDocument();
  });

  it('falls through every layer that is held', async () => {
    const { native, show } = setup();
    const keyboard = createDemoKeyboard();
    native.plug(keyboard);
    // Neither key has anything on layer 3, and Tab nothing on layer 1 either.
    expect([keyboard.keymap[3]?.[0]?.[2], keyboard.keymap[3]?.[1]?.[0]]).toEqual([1, 1]);
    native.shown = { show: 'layer', layer: 3, below: [1, 0] };
    show();
    const drawn = await screen.findByRole('group', { name: /^Layer 3/ });
    expect(within(drawn).getByRole('img', { name: 'KC_F2: F2' }).parentElement).toHaveClass(
      'below',
    );
    expect(within(drawn).getByRole('img', { name: 'KC_TAB: Tab' })).toBeInTheDocument();
  });

  it('shows the latest layer when an earlier one took longer to read', async () => {
    const { native, show } = setup();
    native.plug(createDemoKeyboard());
    show();
    await screen.findByRole('group', { name: 'Hotkeys' });
    let answer = () => {};
    const plugins = native.plugins.bind(native);
    native.plugins = async () => {
      native.plugins = plugins;
      await new Promise<void>((resolve) => (answer = resolve));
      return plugins();
    };
    native.showOverlay({ show: 'layer', layer: 1, below: [0] });
    native.showOverlay({ show: 'layer', layer: 2, below: [0] });
    await screen.findByRole('heading', { name: 'Layer 2 · Mac' });
    answer();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.getByRole('heading')).toHaveTextContent('Layer 2 · Mac');
  });

  it('says for a moment what a hotkey did, or why it failed', async () => {
    const { native, show } = setup();
    native.shown = { show: 'label', text: 'Sound: Headset', failed: false };
    show();
    expect(await screen.findByText('Sound: Headset')).toBeInTheDocument();
    expect(screen.queryByRole('heading')).not.toBeInTheDocument();
    native.showOverlay({ show: 'label', text: 'The last hotkey failed: no', failed: true });
    expect(await screen.findByText('The last hotkey failed: no')).toHaveClass('failed');

    // The hotkeys take its place, and nothing is left when the window goes away.
    native.showOverlay();
    expect(await screen.findByRole('heading', { name: 'Default' })).toBeInTheDocument();
    expect(screen.queryByText(/failed/)).not.toBeInTheDocument();
    native.showOverlay(null);
    await waitFor(() => expect(screen.queryByRole('heading')).not.toBeInTheDocument());
  });

  it('says when it cannot draw a layer', async () => {
    const { native, show } = setup();
    native.shown = { show: 'layer', layer: 1, below: [0] };
    show();
    expect(await screen.findByRole('heading', { name: 'Layer 1' })).toBeInTheDocument();
    expect(screen.getByText('The keyboard did not tell what its keys do.')).toBeInTheDocument();
  });

  it('lists them when the keyboard is unknown', async () => {
    const { native, show } = setup();
    show();
    expect(await screen.findAllByRole('listitem')).toHaveLength(5);
    native.profiles.profiles = [];
    native.showOverlay();
    expect(await screen.findByText('No hotkeys here yet.')).toBeInTheDocument();
  });
});
