import { describe, expect, it } from 'vitest';
import type { LayoutKey } from '$lib/definition/types';
import { fitUnit, KEY_GAP, keyBox } from './geometry';

const base: LayoutKey = {
  index: 0,
  row: 0,
  col: 0,
  x: 1,
  y: 2,
  w: 1.5,
  h: 1,
  x2: 0,
  y2: 0,
  w2: 1.5,
  h2: 1,
  r: 0,
  rx: 0,
  ry: 0,
  option: null,
};

describe('key geometry', () => {
  it('positions a key in pixels', () => {
    const box = keyBox(base, 40);
    expect(box.style).toBe(`left:40px;top:80px;width:${60 - KEY_GAP}px;height:${40 - KEY_GAP}px;`);
    expect(box.secondary).toBeNull();
  });

  it('adds rotation and secondary rectangles', () => {
    const box = keyBox({ ...base, r: 10, rx: 2, ry: 3, x2: -0.25, w2: 1.75, h2: 2 }, 40);
    expect(box.style).toContain('transform-origin:40px 40px;transform:rotate(10deg);');
    expect(box.secondary).toBe(
      `left:-10px;top:0px;width:${70 - KEY_GAP}px;height:${80 - KEY_GAP}px;`,
    );
  });

  it('fits the layout into the available width', () => {
    expect(fitUnit(16, 800, 64)).toBe(50);
    expect(fitUnit(16, 2000, 64)).toBe(64);
    expect(fitUnit(16, 100, 64)).toBe(24);
    expect(fitUnit(0, 800, 64)).toBe(64);
    expect(fitUnit(16, 0, 64)).toBe(64);
  });
});
