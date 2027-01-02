import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { downloadJson } from '$lib/utils/files';
import type * as Files from '$lib/utils/files';
import { connectedDemo } from '../../test/controller';
import { collectDesktop } from '$lib/backup/desktop';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { RestorePointsStore } from '$lib/state/restore-points.svelte';
import { NativeKeyboard } from '$lib/native/keyboard';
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

/** The desktop app, with a keyboard of its own or none. */
async function desktop({ keyboard = true } = {}) {
  const native = new FakeNative();
  const context = await connectedDemo();
  const { controller, device, confirm } = context;
  await controller.disconnect();
  if (keyboard) await controller.connect(new NativeKeyboard(native, native.plug(device)));
  const profiles = new ProfilesStore(native);
  await profiles.load();
  const plugins = new PluginsStore(native);
  await plugins.load();
  const restorePoints = new RestorePointsStore({ controller, native }, confirm.ask);
  render(ConfirmDialog, { props: { store: confirm } });
  render(SettingsTab, { props: { ...context, native, profiles, plugins, restorePoints } });
  const messages = () => context.toasts.items.map(({ message }) => message);
  return { ...context, native, profiles, plugins, restorePoints, messages };
}

/** Clicks a button, then the one that agrees to the question about it. */
async function agree(button: string | RegExp, answer: string) {
  await fireEvent.click(await screen.findByRole('button', { name: button }));
  const dialog = await screen.findByRole('dialog');
  const question = dialog.textContent;
  await fireEvent.click(within(dialog).getByRole('button', { name: answer }));
  return question;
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
    expect(dialog).toHaveTextContent('It can start these programs: calc.');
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

  it('goes back to a copy from before a reset', async () => {
    const { controller, device, native, restorePoints } = await desktop();
    await controller.setKeycode(0, 0, 0, 0x04);
    const question = await agree('Reset keymap', 'Reset keymap');
    expect(question).toContain('A copy of how it is now is kept');
    await waitFor(() => expect(device.keymap[0]?.[0]?.[0]).toBe(0x29));

    const card = within(screen.getByRole('region', { name: 'Restore points' }));
    expect(card.getByText(/Before the keymap was reset · NUT65/)).toBeInTheDocument();
    expect(await agree(/^Restore the copy of/, 'Restore')).toContain('replaced with the copy of');
    await waitFor(() => expect(device.keymap[0]?.[0]?.[0]).toBe(0x04));
    // There is a way back from that as well.
    expect(native.history.map(({ cause }) => cause)).toEqual(['restore', 'keymap-reset']);
    await waitFor(() => expect(restorePoints.points).toHaveLength(2));
    expect(card.getAllByRole('button')).toHaveLength(2);
  });

  it('keeps a copy before a factory reset', async () => {
    const { native, messages } = await desktop();
    await agree('Factory reset', 'Factory reset');
    await waitFor(() => expect(messages()).toContain('The keyboard was reset to its defaults.'));
    expect(native.history).toMatchObject([{ cause: 'factory-reset', keyboard: 'NUT65' }]);
  });

  it('is locked while the lights are off, when the keyboard cannot tell its own', async () => {
    const { controller, plugins, restorePoints } = await desktop();
    await restorePoints.daily();
    await plugins.turnOff(true);
    const button = (name: string | RegExp) => screen.getByRole('button', { name });
    await waitFor(() => expect(button('Export backup')).toBeDisabled());
    expect(screen.getByLabelText('Restore backup file')).toBeDisabled();
    expect(button(/^Restore the copy of/)).toBeDisabled();
    expect(button('Factory reset')).toBeDisabled();
    expect(button('Reset keymap')).toBeEnabled();
    expect(screen.getAllByText(/The lights are off/).length).toBe(3);

    await plugins.turnOff(false);
    await waitFor(() => expect(button('Export backup')).toBeEnabled());
    // Without a keyboard there is no lighting to get wrong.
    await plugins.turnOff(true);
    await controller.disconnect();
    await waitFor(() => expect(button('Export backup')).toBeEnabled());
  });

  it('does not restore lighting when the lights go off before the answer', async () => {
    const { controller, device, native, messages } = await desktop();
    const backup = { ...controller.exportBackup(), layers: [Array<string>(90).fill('KC_A')] };
    await fireEvent.change(screen.getByLabelText('Restore backup file'), {
      target: { files: [new File([JSON.stringify(backup)], 'backup.json')] },
    });
    const dialog = await screen.findByRole('dialog');
    await native.turnLightsOff(true);
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Restore' }));
    await waitFor(() =>
      expect(messages()).toContain('Restore failed: the lights were turned off.'),
    );
    expect(device.keymap[0]?.[0]?.[0]).toBe(0x29);
  });

  it('keeps edits of profiles when a backup holds only a keyboard', async () => {
    const { controller, native, profiles, messages } = await desktop();
    profiles.hold();
    profiles.profiles[0]!.name = 'Edited';
    await fireEvent.change(screen.getByLabelText('Restore backup file'), {
      target: { files: [new File([JSON.stringify(controller.exportBackup())], 'backup.json')] },
    });
    const dialog = await screen.findByRole('dialog');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(messages()).toContain('Backup restored.'));
    expect(profiles.profiles[0]?.name).toBe('Edited');
    // The copy of how it was has the last one, too.
    const was = { profiles: { profiles: [{ name: 'Edited' }] } };
    expect(native.history[0]).toMatchObject({ cause: 'restore', setup: { desktop: was } });
  });

  it('says when a copy cannot have the lighting', async () => {
    const { native } = await desktop();
    native.ownLighting = false;
    expect(await agree('Factory reset', 'Cancel')).toContain('but without the lighting');
  });

  it('says when a backup has no lighting', async () => {
    const { native, messages } = await desktop();
    native.ownLighting = false;
    await fireEvent.click(screen.getByRole('button', { name: 'Export backup' }));
    await waitFor(() => expect(messages()[0]).toMatch(/^The backup has no lighting/));
    expect(vi.mocked(downloadJson).mock.lastCall?.[1]).not.toHaveProperty('customValues');
  });

  it('backs up and restores what is on this computer without a keyboard', async () => {
    const { native, profiles, messages } = await desktop({ keyboard: false });
    expect(screen.getByText(/more once a keyboard is connected/)).toBeInTheDocument();
    for (const name of ['This keyboard', 'Resets']) {
      expect(screen.queryByRole('heading', { name })).not.toBeInTheDocument();
    }
    await fireEvent.click(screen.getByRole('button', { name: 'Export backup' }));
    await waitFor(() => expect(vi.mocked(downloadJson)).toHaveBeenCalled());
    const [name, backup] = vi.mocked(downloadJson).mock.lastCall!;
    expect(name).toMatch(/^rust-via-/);

    native.profiles.profiles = [];
    await profiles.reload();
    await fireEvent.change(screen.getByLabelText('Restore backup file'), {
      target: { files: [new File([JSON.stringify(backup)], 'all.json')] },
    });
    const dialog = await screen.findByRole('dialog');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(messages()).toContain('Backup restored.'));
    expect(profiles.profiles).toHaveLength(1);
  });
});
