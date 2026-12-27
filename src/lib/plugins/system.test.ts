import { describe, expect, it } from 'vitest';
import { DEFAULT_SYSTEM, describeChip, systemFrame, type SystemSettings } from './system';

const settings: SystemSettings = {
  ...DEFAULT_SYSTEM,
  cool: 40,
  hot: 80,
  coolColor: '#0000ff',
  hotColor: '#ff0000',
};
const vitals = { cpu: { temperature: 90, load: 25 }, gpu: { temperature: 40, load: 0 } };
// The preview counts hues in 256 steps, so colours come out a hair off.
const near = (...color: number[]) => color.map((part) => expect.closeTo(part, -1));
const RED = near(255, 0, 0);
const BLUE = near(0, 0, 255);

describe('the system monitor', () => {
  it('shows heat from the cool to the hot colour', () => {
    expect(systemFrame(settings, vitals)).toEqual({
      meters: [
        { fill: 100, color: RED },
        { fill: 100, color: BLUE },
      ],
    });
    const between = { ...vitals, cpu: { temperature: 60, load: 25 } };
    const frame = systemFrame({ ...settings, chips: 'cpu' }, between);
    // Half way from blue to red is green, as on a heat map.
    expect(frame).toMatchObject({ meters: [{ color: near(0, 255, 0) }] });
  });

  it('fills the bar with load, and never leaves it dark', () => {
    const frame = systemFrame({ ...settings, measure: 'load', style: 'fill' }, vitals);
    expect(frame).toMatchObject({ meters: [{ fill: 25 }, { fill: 5, color: BLUE }] });
  });

  it('leaves out what the computer does not tell', () => {
    const none = { temperature: null, load: null };
    expect(systemFrame(settings, { cpu: none, gpu: none })).toBeNull();
    expect(systemFrame(settings, { ...vitals, cpu: none })).toMatchObject({
      meters: [{ color: BLUE }],
    });
    expect(describeChip(none)).toBe('temperature unknown');
    expect(describeChip({ temperature: 51.6, load: 3.2 })).toBe('52 °C · 3% busy');
  });
});
