import { render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
import { DefinitionRegistry } from '$lib/definition/registry';
import { createDemoKeyboard } from '$lib/device/demo';
import type { Binding } from '$lib/profiles/model';
import { FakeNative } from '../../test/fake-native';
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
    expect(keyboard).toHaveTextContent('ESC');
    // This keyboard has F1 on another layer only, so there is nowhere to draw it.
    expect(screen.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
      'F1 Open help',
      'Ctrl+Shift+F2 Open notes',
    ]);
    expect(screen.queryByText(/nothing/)).not.toBeInTheDocument();

    // Shown again for another app.
    native.setStatus({ profile: 'Default', app: 'firefox' });
    native.showOverlay();
    await waitFor(() => expect(keyboard).toHaveTextContent('Open calc'));
    expect(screen.getByText('for firefox')).toBeInTheDocument();
  });

  it('lists them when the keyboard is unknown', async () => {
    const { native, show } = setup();
    show();
    expect(await screen.findAllByRole('listitem')).toHaveLength(4);
    native.profiles.profiles = [];
    native.showOverlay();
    expect(await screen.findByText('No hotkeys here yet.')).toBeInTheDocument();
  });
});
