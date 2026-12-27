import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { downloadJson } from '$lib/utils/files';
import type * as Files from '$lib/utils/files';
import { connectedDemo } from '../../test/controller';
import { collectDesktop } from '$lib/backup/desktop';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { FakeNative } from '../../test/fake-native';
import ConfirmDialog from '../common/ConfirmDialog.svelte';
import SettingsTab from './SettingsTab.svelte';

vi.mock('$lib/utils/files', async (importOriginal) => ({
  ...(await importOriginal<typeof Files>()),
  downloadJson: vi.fn(),
}));

async function setup(native: FakeNative | null = null) {
  const context = await connectedDemo();
  const profiles = native && new ProfilesStore(native);
  await profiles?.load();
  render(ConfirmDialog, { props: { store: context.confirm } });
  render(SettingsTab, { props: { ...context, native, profiles } });
  return { ...context, profiles };
}

describe('SettingsTab', () => {
  it('shows information about the keyboard', async () => {
    await setup();
    expect(screen.getByText('0x342D / 0xE51A')).toBeInTheDocument();
    expect(screen.getByText('NUT65 (demo)')).toBeInTheDocument();
    expect(screen.getByText('16 (896 bytes)')).toBeInTheDocument();
    expect(screen.getAllByText('Built in').length).toBeGreaterThan(0);
  });

  it('exports a backup file', async () => {
    await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Export backup' }));
    await waitFor(() =>
      expect(vi.mocked(downloadJson)).toHaveBeenCalledWith(
        expect.stringMatching(/^nut65-\d{4}-\d{2}-\d{2}\.json$/),
        expect.objectContaining({ name: 'NUT65' }),
      ),
    );
  });

  it('backs up and restores what the desktop app keeps, after showing what it starts', async () => {
    const native = new FakeNative();
    native.profiles.profiles[0]!.bindings.push({
      trigger: 'F1',
      action: 'run',
      value: 'calc',
      when: 'press',
      enabled: true,
    });
    const { controller, profiles } = await setup(native);
    await fireEvent.click(screen.getByRole('button', { name: 'Export backup' }));
    const desktop = await collectDesktop(native);
    await waitFor(() =>
      expect(vi.mocked(downloadJson)).toHaveBeenLastCalledWith(
        expect.any(String),
        expect.objectContaining({ desktop }),
      ),
    );

    native.profiles.profiles = [];
    await profiles!.reload();
    const file = new File([JSON.stringify({ ...controller.exportBackup(), desktop })], 'all.json');
    await fireEvent.change(screen.getByLabelText('Restore backup file'), {
      target: { files: [file] },
    });
    const dialog = await screen.findByRole('dialog');
    expect(dialog).toHaveTextContent('Its hotkeys can start: calc.');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(profiles!.bindings).toHaveLength(1));
  });

  it('restores a backup after confirmation', async () => {
    const { controller, device } = await setup();
    const backup = controller.exportBackup();
    backup.layers[0]![0] = 'KC_F13';
    const file = new File([JSON.stringify(backup)], 'backup.json', { type: 'application/json' });
    await fireEvent.change(screen.getByLabelText('Restore backup file'), {
      target: { files: [file] },
    });
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(device.keymap[0]?.[0]?.[0]).toBe(0x68));
  });

  it('resets the keymap after confirmation and can be cancelled', async () => {
    const { controller, device } = await setup();
    await controller.setKeycode(0, 0, 0, 0x04);

    await fireEvent.click(screen.getByRole('button', { name: 'Reset keymap' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(device.keymap[0]?.[0]?.[0]).toBe(0x04);

    await fireEvent.click(screen.getByRole('button', { name: 'Reset keymap' }));
    const dialog = await screen.findByRole('dialog');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Reset keymap' }));
    await waitFor(() => expect(device.keymap[0]?.[0]?.[0]).toBe(0x29));
  });

  it('loads and removes custom definitions', async () => {
    await setup();
    const definition = {
      name: 'Custom board',
      vendorId: '0x1',
      productId: '0x2',
      matrix: { rows: 1, cols: 1 },
      layouts: { keymap: [['0,0']] },
      menus: [],
    };
    const file = new File([JSON.stringify(definition)], 'board.json');
    await fireEvent.change(screen.getByLabelText('VIA definition file'), {
      target: { files: [file] },
    });
    expect(await screen.findByText('Custom board')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove' }));
    await waitFor(() => expect(screen.queryByText('Custom board')).not.toBeInTheDocument());
  });
});
