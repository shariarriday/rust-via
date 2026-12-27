import { describe as group, expect, it } from 'vitest';
import { DEFAULT_PROGRESS, describe, progressFrame } from './progress';

const settings = { ...DEFAULT_PROGRESS, taskColor: '#00ff00', mediaColor: '#0000ff' };
const task = (done: number | null) => ({ name: 'Chrome', done });
const song = { name: '', done: 0.25 };

group('progress', () => {
  it('shows tasks first and then media, two at most', () => {
    expect(progressFrame(settings, { tasks: [task(0.374)], media: song })).toEqual({
      meters: [
        { fill: 37, color: [0, 255, 0] },
        { fill: 25, color: [0, 0, 255] },
      ],
    });
    const three = progressFrame(settings, { tasks: [task(null), task(0.5)], media: song });
    expect(three).toMatchObject({ meters: [{ fill: null }, { fill: 50 }] });
    expect(progressFrame(settings, { tasks: [], media: null })).toBeNull();
  });

  it('names what is under way', () => {
    expect(describe(task(0.374), 'A program')).toBe('Chrome · 37%');
    expect(describe(task(null), 'A program')).toBe('Chrome · busy');
    expect(describe(song, 'Media')).toBe('Media · 25%');
  });
});
