import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { meters, sampleUsage, usageSetup } from '$lib/lighting/usage';
import { UsageStore } from '$lib/state/usage.svelte';
import { FakeNative } from '../../test/fake-native';
import UsageCard from './UsageCard.svelte';

describe('Usage monitor', () => {
  it('keeps warning colours tied to used percentage and handles unavailable readings', () => {
    const { settings, readings } = sampleUsage();
    settings.mode = 'split';
    settings.remaining = true;
    expect(meters(settings, readings)).toMatchObject([
      { name: 'Claude', fill: 65, color: '#28d889' },
      { name: 'Codex', fill: 8, color: '#ff4057' },
    ]);
    settings.metric = 'secondary';
    readings.codex.secondary = null;
    expect(meters(settings, readings)).toMatchObject([
      { fill: 26, color: '#ffb429' },
      { fill: 0, label: 'No data' },
    ]);
    settings.mode = 'auto';
    readings.active = null;
    expect(meters(settings, readings)).toEqual([]);
    readings.active = 'codex';
    settings.metric = 'task';
    readings.codexTask = null;
    expect(meters(settings, readings)).toMatchObject([{ name: 'Codex', label: 'Idle' }]);
  });

  it('uses the installed executable in setup examples without overwriting any files', () => {
    const path = 'C:\\Program Files\\rust-via.exe';
    const claude = usageSetup(path, 'claude');
    expect(JSON.parse(claude)).toMatchObject({
      statusLine: { command: '"C:/Program Files/rust-via.exe" --usage claude status' },
    });
    expect(claude).toContain('--usage claude busy');
    const codex = usageSetup(path, 'codex');
    expect(codex).toContain('--usage codex done');
    expect(codex).toContain('Interrupt');
    expect(codex).not.toContain('statusLine');
  });

  it('validates, persists and disables the desktop monitor', async () => {
    const native = new FakeNative();
    native.usage.output = 'unsupported';
    const store = new UsageStore(native);
    render(UsageCard, { props: { store, demo: false } });
    const source = screen.getByLabelText('Monitor source');
    await waitFor(() => expect(source).toBeEnabled());
    await fireEvent.change(source, { target: { value: 'split' } });
    expect(screen.getByText('Claude · 35% used')).toBeVisible();
    expect(screen.getByText('Codex · 92% used')).toBeVisible();
    const save = screen.getByRole('button', { name: 'Save monitor' });
    await fireEvent.input(screen.getByLabelText('Warning threshold'), { target: { value: '95' } });
    expect(save).toBeDisabled();
    await fireEvent.input(screen.getByLabelText('Warning threshold'), { target: { value: '40' } });
    await fireEvent.input(screen.getByLabelText('Critical colour'), {
      target: { value: '#112233' },
    });
    await fireEvent.click(save);
    await waitFor(() => expect(store.dirty).toBe(false));
    expect(native.usage.settings).toMatchObject({
      mode: 'split',
      warning: 40,
      colors: ['#28d889', '#ffb429', '#112233'],
    });
    expect(screen.getByText(/Preview only.*firmware/)).toBeVisible();
    await fireEvent.change(source, { target: { value: 'off' } });
    native.rejectSave = 'Disk full';
    await fireEvent.click(screen.getByText('Save monitor'));
    expect(await screen.findByRole('alert')).toHaveTextContent('Disk full');
    expect(native.usage.settings.mode).toBe('split');
    await fireEvent.click(screen.getByText('Cancel'));
    expect(source).toHaveValue('split');
    await fireEvent.change(source, { target: { value: 'off' } });
    await fireEvent.click(screen.getByText('Save monitor'));
    expect(native.usage.settings.mode).toBe('off');
  });
});
