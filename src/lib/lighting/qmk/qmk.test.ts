import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { collectControls } from '$lib/definition/menus';
import { effectNamed, type Point, type Settings } from './effects';
import { abs8, atan2, cos8, hsvToLed, scale16by8, scale8, sin8 } from './math';

// Expected values are worked out by hand from QMK's source.

describe('8-bit maths', () => {
  it('scales, wraps and rounds down as lib8tion does', () => {
    expect(scale8(255, 160)).toBe(159);
    expect(scale8(-256, 160)).toBe(0);
    expect(scale16by8(65_536 + 1000, 32)).toBe(125);
    expect(abs8(-3)).toBe(3);
    expect(abs8(-128)).toBe(-128);
  });

  it('draws a sine wave around 128', () => {
    expect([0, 32, 64, 128, 192].map(sin8)).toEqual([128, 218, 255, 128, 1]);
    expect(cos8(0)).toBe(255);
  });

  it('measures angles with 256 steps to a turn', () => {
    expect(atan2(0, 1)).toBe(0);
    expect(atan2(1, 1)).toBe(32);
    expect(atan2(1, 0)).toBe(64);
    expect(atan2(1, -1)).toBe(96);
    expect(atan2(0, -1)).toBe(128);
    expect(atan2(-1, 0)).toBe(192);
  });

  it('turns hues into LED brightnesses', () => {
    const led = (h: number, s = 255) => Object.values(hsvToLed({ h, s, v: 160 }));
    expect(led(0)).toEqual([160, 0, 0]);
    expect(led(43)).toEqual([158, 160, 0]);
    expect(led(85)).toEqual([0, 160, 0]);
    expect(led(170)).toEqual([0, 0, 160]);
    expect(led(255)).toEqual([160, 0, 0]);
    expect(led(99, 0)).toEqual([160, 160, 160]);
  });
});

describe('effects', () => {
  const settings: Settings = { h: 0, s: 255, v: 160, speed: 127 };
  const at = (name: string, point: Partial<Point>, ms: number, change: Partial<Settings> = {}) =>
    effectNamed(name)!.color({ ...settings, ...change }, { x: 0, y: 0, ...point }, ms);

  it('moves a rainbow along the keys', () => {
    expect(at('Cycle Left Right', { x: 224 }, 1000).h).toBe(99);
    expect(at('Cycle Left Right', { x: 0 }, 1000).h).toBe(131);
    expect(at('Cycle Up Down', { y: 51 }, 1000).h).toBe(182);
    expect(at('Cycle All', { x: 7 }, 1000).h).toBe(125);
  });

  it('spreads a gradient that the speed setting stretches', () => {
    expect(at('Gradient Left Right', { x: 224 }, 5, { speed: 255 }).h).toBe(185);
    expect(at('Gradient Left Right', { x: 224 }, 5, { speed: 0, h: 12 }).h).toBe(12);
  });

  it('breathes between dark and the chosen brightness', () => {
    expect(at('Breathing', {}, 0, { speed: 255 }).v).toBe(0);
    expect(at('Breathing', {}, 529, { speed: 255 }).v).toBe(158);
  });

  it('moves a band of light', () => {
    expect(at('Band Val', { x: 0 }, 0, { speed: 3 }).v).toBe(0);
    expect(at('Band Val', { x: 0 }, 28 * 256, { speed: 3 }).v).toBe(100);
  });

  it('turns beams, starting along the board', () => {
    expect(at('Dual Beacon', { x: 224, y: 32 }, 0).h).toBe(111);
    expect(at('Dual Beacon', { x: 0, y: 32 }, 0).h).toBe(145);
    expect(at('Rainbow Pinwheels', { x: 112, y: 32 }, 0).h).toBe(166);
  });

  it('circles the centre', () => {
    expect(at('Cycle Pinwheel', { x: 112, y: 64 }, 0).h).toBe(64);
    expect(at('Cycle Out In', { x: 112, y: 64 }, 0).h).toBe(48);
  });

  it('knows every effect of the NUT65 and which cannot be calculated', () => {
    const menu = collectControls(NUT65_DEFINITION.menus).find((c) => /matrix_effect$/.test(c.id))!;
    const of = (kind: string | undefined) =>
      menu.choices.map((c) => c.label).filter((label) => effectNamed(label)?.kind === kind);
    expect(of(undefined)).toEqual(['All Off', 'Close All']);
    expect(of('random')).toEqual([
      'Raindrops',
      'Jellybean Raindrops',
      'Pixel Rain',
      'Pixel Flow',
      'Pixel Fractal',
      'Digital Rain',
    ]);
    expect(of('typing')).toHaveLength(13);
    expect(at('Splash', {}, 0).v).toBe(0);
  });

  it('gives every effect a colour in range, wherever and whenever', () => {
    const menu = collectControls(NUT65_DEFINITION.menus).find((c) => /matrix_effect$/.test(c.id))!;
    for (const { label } of menu.choices) {
      const effect = effectNamed(label);
      for (const ms of [0, 1, 777, 65_535, 4_000_000_000]) {
        for (const x of [0, 113, 224]) {
          const color = effect?.color({ ...settings, speed: 255 }, { x, y: 38 }, ms);
          for (const byte of Object.values(color ?? {})) {
            expect(byte, label).toSatisfy((v: number) => Number.isInteger(v) && v >= 0 && v < 256);
          }
        }
      }
    }
  });

  it('shows the chosen colour for effects it has never heard of', () => {
    expect(at('Vendor Special', {}, 500, { h: 40 })).toEqual({ h: 40, s: 255, v: 160 });
  });
});
