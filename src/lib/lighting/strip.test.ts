import { describe, expect, it } from 'vitest';
import { drawFrame } from './strip';

describe('drawFrame', () => {
  it('fills meters side by side', () => {
    const colors = drawFrame(
      {
        meters: [
          { fill: 50, color: [0, 255, 0] },
          { fill: 0, color: [255, 0, 0] },
        ],
      },
      8,
    );
    expect(colors).toEqual(['#00ff00', '#00ff00', ...Array<string>(6).fill('#000000')]);
  });

  it('moves a light while something is busy', () => {
    const busy = { meters: [{ fill: null, color: [0, 0, 255] as const }] };
    const lit = (ms: number) => drawFrame(busy, 20, ms).filter((color) => color !== '#000000');
    expect(lit(0)).toHaveLength(5);
    expect(drawFrame(busy, 20, 400)).not.toEqual(drawFrame(busy, 20, 0));
  });

  it('blends colours into each other', () => {
    const colors = drawFrame(
      {
        colors: [
          [0, 0, 0],
          [200, 100, 0],
        ],
      },
      3,
    );
    expect(colors).toEqual(['#000000', '#643200', '#c86400']);
    expect(drawFrame({ colors: [[1, 2, 3]] }, 2)).toEqual(['#010203', '#010203']);
  });
});
