import { describe, expect, it } from 'vitest';
import { DEFAULT_USAGE, meters, sampleUsage, stripMeters, usageSetup } from './usage';

describe('usage meters', () => {
  it('keeps warning colours tied to used percentage and handles missing readings', () => {
    const settings = { ...structuredClone(DEFAULT_USAGE), remaining: true };
    const readings = sampleUsage();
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

  it('draws a moving light for a task without a percentage', () => {
    const settings = { ...DEFAULT_USAGE, metric: 'task' as const };
    expect(stripMeters(meters(settings, sampleUsage()))).toEqual([
      { fill: null, color: [40, 216, 137] },
      { fill: 60, color: [40, 216, 137] },
    ]);
  });

  it('uses the installed program in setup examples', () => {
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
});
