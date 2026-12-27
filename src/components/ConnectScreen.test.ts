import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { udevRules } from '$lib/device/access';
import type { KeyboardRefusal } from '$lib/native';
import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
import { DefinitionRegistry } from '$lib/definition/registry';
import ConnectScreen from './ConnectScreen.svelte';

const nut65 = { path: '/dev/hidraw3', vendorId: 0x342d, productId: 0xe51a, name: 'NUT65' };

function setup(refusal: KeyboardRefusal) {
  const registry = new DefinitionRegistry(null, []);
  const controller = new KeyboardController({ registry, notify: vi.fn() });
  render(ConnectScreen, {
    props: { controller, desktop: true, plugged: null, refusal, onconnect: vi.fn() },
  });
}

describe('ConnectScreen', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('gives the udev rules that let Linux open the keyboard, ready to copy', async () => {
    const writeText = vi.fn(async (_text: string) => {});
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    setup({ keyboard: nut65, reason: 'Permission denied (os error 13)', system: 'linux' });
    expect(screen.getByRole('status')).toHaveTextContent('NUT65 (0x342D:0xE51A) is plugged in.');
    expect(screen.getByText('/etc/udev/rules.d/70-rust-via-342d-e51a.rules')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Copy the lines' }));
    expect(writeText).toHaveBeenCalledWith(udevRules(nut65));
    expect(await screen.findByText('Copied.')).toBeInTheDocument();

    writeText.mockRejectedValueOnce(new Error('not allowed'));
    await fireEvent.click(screen.getByRole('button', { name: 'Copy the lines' }));
    expect(await screen.findByText('Select the lines and copy them.')).toBeInTheDocument();
  });

  it('points at other programs on Windows', () => {
    setup({ keyboard: nut65, reason: 'Access is denied. (os error 5)', system: 'windows' });
    expect(screen.getByText(/Access is denied/)).toBeInTheDocument();
    expect(screen.getByText(/Another program may be using it/)).toBeInTheDocument();
    expect(screen.queryByText(/udev/)).not.toBeInTheDocument();
  });

  it('says when keyboards cannot be looked for at all', () => {
    setup({ keyboard: null, reason: 'Failed to initialize hidapi', system: 'linux' });
    expect(
      screen.getByRole('heading', { name: 'Keyboards cannot be reached' }),
    ).toBeInTheDocument();
    expect(screen.getByText(/Failed to initialize hidapi/)).toBeInTheDocument();
  });
});
